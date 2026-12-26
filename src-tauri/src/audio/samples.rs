//! Loads the bundled piano samples (`nNNN_vL.ogg`, NNN = MIDI root, L = velocity layer).

use anyhow::{anyhow, Result};
use rayon::prelude::*;
use std::fs::File;
use std::path::Path;
use std::sync::Arc;

use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error as SymErr;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;

pub struct Zone {
    pub root: u8,
    pub layer: u8,
    /// Mono samples at `SampleBank::sr`.
    pub data: Arc<[i16]>,
}

pub struct SampleBank {
    pub sr: u32,
    pub zones: Vec<Zone>,
    pub layers: u8,
    /// For each MIDI note: index into `zones` per layer (layer 1 at index 0).
    map: Vec<[usize; 4]>,
}

/// Approximate velocity each recorded layer corresponds to.
pub const LAYER_VEL: [f32; 4] = [30.0, 60.0, 90.0, 116.0];

pub fn decode_file(path: &Path) -> Result<(u32, Vec<f32>)> {
    let file = Box::new(File::open(path)?);
    let mss = MediaSourceStream::new(file, Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, mss, FormatOptions::default(), MetadataOptions::default())
        .map_err(|e| anyhow!("probe {}: {e}", path.display()))?;
    let track = format.default_track(TrackType::Audio).ok_or_else(|| anyhow!("no audio track"))?;
    let params = track.codec_params.as_ref().and_then(|p| p.audio()).ok_or_else(|| anyhow!("no audio params"))?.clone();
    let track_id = track.id;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(&params, &AudioDecoderOptions::default())
        .map_err(|e| anyhow!("decoder: {e}"))?;
    let mut mono: Vec<f32> = Vec::new();
    let mut tmp: Vec<f32> = Vec::new();
    let mut sr = 48000u32;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(SymErr::IoError(_)) => break,
            Err(e) => return Err(anyhow!("read: {e}")),
        };
        if packet.track_id != track_id {
            continue;
        }
        match decoder.decode(&packet) {
            Ok(buf) => {
                sr = buf.spec().rate();
                let ch = buf.spec().channels().count().max(1);
                tmp.resize(buf.samples_interleaved(), 0.0);
                buf.copy_to_slice_interleaved(&mut tmp);
                for frame in tmp.chunks_exact(ch) {
                    mono.push(frame.iter().sum::<f32>() / ch as f32);
                }
            }
            Err(SymErr::DecodeError(_)) => continue,
            Err(e) => return Err(anyhow!("decode: {e}")),
        }
    }
    Ok((sr, mono))
}

fn max_secs(root: u8) -> f32 {
    if root < 48 {
        8.0
    } else if root < 72 {
        6.0
    } else {
        4.5
    }
}

impl SampleBank {
    pub fn load_dir(dir: &Path) -> Result<Self> {
        let mut entries: Vec<(u8, u8, std::path::PathBuf)> = Vec::new();
        for e in std::fs::read_dir(dir)? {
            let p = e?.path();
            let Some(name) = p.file_stem().and_then(|s| s.to_str()) else { continue };
            // nNNN_vL
            if name.len() != 7 || !name.starts_with('n') || &name[4..6] != "_v" {
                continue;
            }
            let (Ok(root), Ok(layer)) = (name[1..4].parse::<u8>(), name[6..7].parse::<u8>()) else { continue };
            if (1..=4).contains(&layer) {
                entries.push((root, layer, p));
            }
        }
        if entries.is_empty() {
            return Err(anyhow!("no samples in {}", dir.display()));
        }
        let decoded: Vec<Result<(u8, u8, u32, Vec<f32>)>> = entries
            .par_iter()
            .map(|(root, layer, p)| {
                let (sr, data) = decode_file(p)?;
                Ok((*root, *layer, sr, data))
            })
            .collect();
        let mut zones = Vec::new();
        let mut sr_bank = 0u32;
        let mut layers = 1u8;
        for d in decoded {
            let (root, layer, sr, mut data) = d?;
            sr_bank = sr;
            layers = layers.max(layer);
            let max_len = (max_secs(root) * sr as f32) as usize;
            if data.len() > max_len {
                data.truncate(max_len);
            }
            // Fade out the tail so truncation never clicks.
            let fade = ((0.6 * sr as f32) as usize).min(data.len());
            let n = data.len();
            for i in 0..fade {
                let g = (fade - i) as f32 / fade as f32;
                data[n - fade + i] *= g * g;
            }
            let pcm: Vec<i16> = data.iter().map(|x| (x.clamp(-1.0, 1.0) * 32767.0) as i16).collect();
            zones.push(Zone { root, layer, data: pcm.into() });
        }
        let mut bank = SampleBank { sr: sr_bank, zones, layers, map: vec![[usize::MAX; 4]; 128] };
        bank.build_map();
        Ok(bank)
    }

    fn build_map(&mut self) {
        for note in 0..128u8 {
            for layer in 1..=4u8 {
                let mut best = usize::MAX;
                let mut best_d = i32::MAX;
                for (i, z) in self.zones.iter().enumerate() {
                    if z.layer != layer.min(self.layers) {
                        continue;
                    }
                    let d = (z.root as i32 - note as i32).abs();
                    // prefer pitching down (sounds more natural) on ties
                    let d2 = d * 2 + if (z.root as i32) < (note as i32) { 1 } else { 0 };
                    if d2 < best_d {
                        best_d = d2;
                        best = i;
                    }
                }
                self.map[note as usize][(layer - 1) as usize] = best;
            }
        }
    }

    pub fn layer_for(&self, vel: u8) -> u8 {
        let v = vel as f32;
        let n = self.layers as usize;
        let mut best = 1u8;
        let mut best_d = f32::INFINITY;
        for (i, lv) in LAYER_VEL.iter().take(n).enumerate() {
            let d = (lv - v).abs();
            if d < best_d {
                best_d = d;
                best = i as u8 + 1;
            }
        }
        best
    }

    /// Zone index and the velocity the zone was recorded at.
    pub fn pick(&self, note: u8, vel: u8) -> Option<(usize, f32)> {
        let layer = self.layer_for(vel);
        let z = self.map[note.min(127) as usize][(layer - 1) as usize];
        if z == usize::MAX { None } else { Some((z, LAYER_VEL[(layer - 1) as usize])) }
    }
}
