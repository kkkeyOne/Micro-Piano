//! Spectral "fingerprints" of every piano key in the log-frequency domain.
//!
//! Each key has:
//! * a steady template for a strong and for a soft strike (timbre changes with dynamics);
//! * a sequence of *attack* templates, one per analysis frame after the onset. Different
//!   frequency bands use different window lengths, so right after a strike the high
//!   partials are already fully visible while the fundamental is still fading in. Matching
//!   against onset-synchronous templates removes the "octave-above" ghosts this causes.
//!
//! Defaults are rendered from the bundled piano samples. Calibration replaces them with
//! fingerprints recorded from the user's own instrument, microphone and room.

use anyhow::{anyhow, Result};
use rayon::prelude::*;
use std::io::{Read, Write};
use std::path::Path;

use super::spectrum::{midi_bin, n_log_bins, LogSpectrum, MIDI_HI};
use crate::notes::{NOTE_MIN, NUM_KEYS};

/// Number of onset-synchronous attack frames (~128 ms at 48 kHz).
pub const ATTACK_FRAMES: usize = 24;
/// Steady template: averaged over this range after the onset.
pub const T_FROM: f32 = 0.11;
pub const T_TO: f32 = 0.36;
/// Velocity of the reference render; `level` is measured at this strength.
pub const REF_VEL: u8 = 100;

#[derive(Clone)]
pub struct Templates {
    pub n_bins: usize,
    /// 88 steady templates (strong strike), each L1-normalised.
    pub notes: Vec<Vec<f32>>,
    /// 88 steady templates (soft strike) or empty.
    pub alt: Vec<Vec<f32>>,
    /// ATTACK_FRAMES × 88 attack templates, index `tau * 88 + key`, or empty.
    pub attack: Vec<Vec<f32>>,
    /// Steady activation level of the reference strike, per key.
    pub level: Vec<f32>,
    /// Mean attack level relative to steady level, per attack frame.
    pub attack_gain: Vec<f32>,
    pub calibrated: Vec<bool>,
    pub device: String,
    pub a4: f32,
}

/// Simple onset detector shared by real-time detection and template building, so that
/// "frame τ after the onset" means the same thing in both.
#[derive(Clone)]
pub struct OnsetTracker {
    hist: [f32; 16],
    pos: usize,
    refractory: u32,
}

impl Default for OnsetTracker {
    fn default() -> Self {
        OnsetTracker { hist: [0.0; 16], pos: 0, refractory: 0 }
    }
}

impl OnsetTracker {
    /// `flux` = positive spectral difference, `energy` = total spectral magnitude.
    pub fn update(&mut self, flux: f32, energy: f32) -> bool {
        let base = self.hist.iter().sum::<f32>() / self.hist.len() as f32;
        self.hist[self.pos] = flux;
        self.pos = (self.pos + 1) % self.hist.len();
        if self.refractory > 0 {
            self.refractory -= 1;
            return false;
        }
        let rel = flux / (energy + 1e-9);
        let fire = flux > 2.2 * base + 1e-5 && rel > 0.10;
        if fire {
            self.refractory = 12;
        }
        fire
    }
}

pub struct NoteAnalysis {
    pub steady: Vec<f32>,
    pub attack: Vec<Vec<f32>>,
    pub level: f32,
    pub attack_levels: Vec<f32>,
    /// Frame index of the detected onset within the analysed audio.
    pub onset_frame: usize,
}

impl Templates {
    /// Simple harmonic model, used only if no samples could be loaded.
    pub fn synthetic(a4: f32) -> Self {
        let nb = n_log_bins();
        let mut notes = Vec::with_capacity(NUM_KEYS);
        for i in 0..NUM_KEYS {
            let n = NOTE_MIN as f32 + i as f32;
            let b = 0.0004 * 2f32.powf((n - 21.0) / 24.0);
            let mut t = vec![0.0f32; nb];
            for h in 1..=24 {
                let hf = h as f32;
                let m = n + 12.0 * (hf * (1.0 + b * hf * hf).sqrt()).log2();
                if m > MIDI_HI {
                    break;
                }
                let mut a = 1.0 / hf.powf(1.1);
                if h == 1 && n < 40.0 {
                    a *= 0.35;
                }
                let k = midi_bin(m);
                t[k] += a;
                if k > 0 {
                    t[k - 1] += a * 0.35;
                }
                if k + 1 < nb {
                    t[k + 1] += a * 0.35;
                }
            }
            normalize(&mut t);
            notes.push(t);
        }
        Templates {
            n_bins: nb,
            notes,
            alt: vec![],
            attack: vec![],
            level: vec![0.05; NUM_KEYS],
            attack_gain: vec![],
            calibrated: vec![false; NUM_KEYS],
            device: String::new(),
            a4,
        }
    }

    /// Build templates by rendering every key: `render(note, velocity)` → mono audio at `sr`.
    pub fn from_renders<F>(sr: f32, a4: f32, render: F) -> Self
    where
        F: Fn(u8, u8) -> Vec<f32> + Sync,
    {
        let results: Vec<(NoteAnalysis, NoteAnalysis)> = (0..NUM_KEYS)
            .into_par_iter()
            .map(|i| {
                let note = NOTE_MIN + i as u8;
                let loud = analyze(sr, a4, &render(note, REF_VEL), note);
                let soft = analyze(sr, a4, &render(note, 40), note);
                (loud, soft)
            })
            .collect();
        let nb = n_log_bins();
        let mut t = Templates {
            n_bins: nb,
            notes: Vec::with_capacity(NUM_KEYS),
            alt: Vec::with_capacity(NUM_KEYS),
            attack: vec![vec![0.0; nb]; ATTACK_FRAMES * NUM_KEYS],
            level: Vec::with_capacity(NUM_KEYS),
            attack_gain: vec![0.0; ATTACK_FRAMES],
            calibrated: vec![false; NUM_KEYS],
            device: String::new(),
            a4,
        };
        for (j, (loud, soft)) in results.into_iter().enumerate() {
            for tau in 0..ATTACK_FRAMES {
                // blend strong and soft attack shapes
                let mut a: Vec<f32> = loud.attack[tau].iter().zip(soft.attack[tau].iter()).map(|(x, y)| x + y).collect();
                normalize(&mut a);
                t.attack[tau * NUM_KEYS + j] = a;
                t.attack_gain[tau] += loud.attack_levels[tau] / loud.level.max(1e-9);
            }
            t.notes.push(loud.steady);
            t.alt.push(soft.steady);
            t.level.push(loud.level);
        }
        for g in &mut t.attack_gain {
            *g = (*g / NUM_KEYS as f32).clamp(0.05, 2.0);
        }
        t
    }

    pub fn is_compatible(&self) -> bool {
        self.n_bins == n_log_bins() && self.notes.len() == NUM_KEYS && self.notes.iter().all(|t| t.len() == self.n_bins)
    }

    /// Replace one key with a calibration recording analysis.
    pub fn set_key(&mut self, key: usize, a: &NoteAnalysis) {
        if key >= NUM_KEYS {
            return;
        }
        self.notes[key] = a.steady.clone();
        if self.alt.len() == NUM_KEYS {
            self.alt[key] = a.steady.clone();
        }
        if self.attack.len() == ATTACK_FRAMES * NUM_KEYS && a.attack.len() == ATTACK_FRAMES {
            for tau in 0..ATTACK_FRAMES {
                self.attack[tau * NUM_KEYS + key] = a.attack[tau].clone();
            }
        }
        // Calibration strikes are "normal" strength, the reference is a firm strike.
        self.level[key] = a.level * 1.4;
        self.calibrated[key] = true;
    }

    // ---- compact binary persistence ----

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut buf: Vec<u8> = Vec::new();
        buf.extend_from_slice(b"MQTP");
        let w32 = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
        let wf = |b: &mut Vec<u8>, v: f32| b.extend_from_slice(&v.to_le_bytes());
        w32(&mut buf, 2);
        w32(&mut buf, self.n_bins as u32);
        w32(&mut buf, self.notes.len() as u32);
        w32(&mut buf, self.alt.len() as u32);
        w32(&mut buf, self.attack.len() as u32);
        wf(&mut buf, self.a4);
        let dev = self.device.as_bytes();
        w32(&mut buf, dev.len() as u32);
        buf.extend_from_slice(dev);
        for c in &self.calibrated {
            buf.push(*c as u8);
        }
        for l in &self.level {
            wf(&mut buf, *l);
        }
        w32(&mut buf, self.attack_gain.len() as u32);
        for g in &self.attack_gain {
            wf(&mut buf, *g);
        }
        for set in [&self.notes, &self.alt, &self.attack] {
            for col in set.iter() {
                for v in col {
                    wf(&mut buf, *v);
                }
            }
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut f = std::fs::File::create(path)?;
        f.write_all(&buf)?;
        Ok(())
    }

    pub fn load(path: &Path) -> Result<Self> {
        let mut f = std::fs::File::open(path)?;
        let mut b = Vec::new();
        f.read_to_end(&mut b)?;
        let mut p = 0usize;
        let mut take = |n: usize| -> Result<&[u8]> {
            if p + n > b.len() {
                return Err(anyhow!("truncated template file"));
            }
            let s = &b[p..p + n];
            p += n;
            Ok(s)
        };
        if take(4)? != b"MQTP" {
            return Err(anyhow!("bad template file"));
        }
        let r32 = |s: &[u8]| u32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        let rf = |s: &[u8]| f32::from_le_bytes([s[0], s[1], s[2], s[3]]);
        let ver = r32(take(4)?);
        if ver != 2 {
            return Err(anyhow!("unsupported template version {ver}"));
        }
        let nb = r32(take(4)?) as usize;
        let n_notes = r32(take(4)?) as usize;
        let n_alt = r32(take(4)?) as usize;
        let n_att = r32(take(4)?) as usize;
        let a4 = rf(take(4)?);
        let dl = r32(take(4)?) as usize;
        let device = String::from_utf8_lossy(take(dl)?).to_string();
        let calibrated: Vec<bool> = take(n_notes)?.iter().map(|x| *x != 0).collect();
        let mut level = Vec::with_capacity(n_notes);
        for _ in 0..n_notes {
            level.push(rf(take(4)?));
        }
        let ng = r32(take(4)?) as usize;
        let mut attack_gain = Vec::with_capacity(ng);
        for _ in 0..ng {
            attack_gain.push(rf(take(4)?));
        }
        let mut read_set = |n: usize| -> Result<Vec<Vec<f32>>> {
            let mut out = Vec::with_capacity(n);
            for _ in 0..n {
                let raw = take(nb * 4)?;
                out.push(raw.chunks_exact(4).map(rf).collect());
            }
            Ok(out)
        };
        let notes = read_set(n_notes)?;
        let alt = read_set(n_alt)?;
        let attack = read_set(n_att)?;
        let t = Templates { n_bins: nb, notes, alt, attack, level, attack_gain, calibrated, device, a4 };
        if !t.is_compatible() {
            return Err(anyhow!("template file is from another version"));
        }
        Ok(t)
    }
}

pub fn normalize(t: &mut [f32]) -> f32 {
    let s: f32 = t.iter().sum();
    if s > 1e-12 {
        for v in t.iter_mut() {
            *v /= s;
        }
    }
    s
}

/// Clean up an averaged spectrum into a template for `note`.
///
/// Low-level "skirts" (window leakage, hammer noise) are kept on purpose: the KL
/// divergence used for matching punishes a template that predicts silence where the
/// real spectrum has energy, and other keys would be recruited to fill the gap.
pub fn finish_template(mut t: Vec<f32>, _note: u8) -> (Vec<f32>, f32) {
    let max = t.iter().cloned().fold(0.0f32, f32::max);
    for v in t.iter_mut() {
        *v = (*v - 0.002 * max).max(0.0);
    }
    let level = normalize(&mut t);
    (t, level)
}

/// Analyse a single-note recording; the onset is located with the same tracker the
/// real-time detector uses.
pub fn analyze_recording(sr: f32, a4: f32, audio: &[f32], note: u8, noise: Option<&[f32]>) -> Option<NoteAnalysis> {
    analyze_recording_from(sr, a4, audio, note, noise, 0)
}

/// Like [`analyze_recording`], but the onset is searched only from frame `from` on
/// (calibration captures start with pre-roll that may still hold the previous key).
pub fn analyze_recording_from(sr: f32, a4: f32, audio: &[f32], note: u8, noise: Option<&[f32]>, from: usize) -> Option<NoteAnalysis> {
    let mut spec = LogSpectrum::new(sr, a4);
    let hop = spec.hop;
    let nb = spec.n_bins;
    let mut frames: Vec<Vec<f32>> = Vec::new();
    let mut onset = OnsetTracker::default();
    let mut prev = vec![0.0f32; nb];
    let mut v = vec![0.0f32; nb];
    let mut pos = 0usize;
    let mut fired: Vec<bool> = Vec::new();
    let mut energies: Vec<f32> = Vec::new();
    while pos + hop <= audio.len() {
        spec.push_and_compute(&audio[pos..pos + hop], &mut v);
        pos += hop;
        if let Some(nf) = noise {
            for (x, n) in v.iter_mut().zip(nf) {
                *x = (*x - 1.6 * n).max(0.0);
            }
        }
        let mut flux = 0.0f32;
        let mut energy = 0.0f32;
        for k in 0..nb {
            let d = v[k] - prev[k];
            if d > 0.0 {
                flux += d;
            }
            energy += v[k];
            prev[k] = v[k];
        }
        fired.push(onset.update(flux, energy));
        energies.push(energy);
        frames.push(v.clone());
    }
    // Onset: the first tracker hit that leads into a real part of the note. No absolute
    // level threshold, so quiet line-level inputs (synth volume turned down) work too.
    let emax = energies.iter().cloned().fold(0.0f32, f32::max);
    if emax <= 1e-9 {
        return None;
    }
    let reaches = |i: usize| energies[i..(i + 6).min(energies.len())].iter().cloned().fold(0.0f32, f32::max) > 0.25 * emax;
    let from = from.min(frames.len().saturating_sub(1));
    let f0 = (from..frames.len())
        .find(|&i| fired[i] && energies[i] > 0.02 * emax && reaches(i))
        .or_else(|| (from..frames.len()).find(|&i| energies[i] >= 0.25 * emax).map(|i| i.saturating_sub(1).max(from)))?;
    let frame_dt = hop as f32 / sr;
    let mut attack = Vec::with_capacity(ATTACK_FRAMES);
    let mut attack_levels = Vec::with_capacity(ATTACK_FRAMES);
    for tau in 0..ATTACK_FRAMES {
        let fr = frames.get(f0 + tau).cloned().unwrap_or_else(|| vec![0.0; nb]);
        let (t, l) = finish_template(fr, note);
        attack.push(t);
        attack_levels.push(l);
    }
    let mut acc = vec![0.0f32; nb];
    let mut count = 0;
    for (i, fr) in frames.iter().enumerate().skip(f0) {
        let t = (i - f0) as f32 * frame_dt;
        if t >= T_FROM && t <= T_TO {
            for (a, x) in acc.iter_mut().zip(fr) {
                *a += x;
            }
            count += 1;
        }
    }
    if count == 0 {
        return None;
    }
    for a in &mut acc {
        *a /= count as f32;
    }
    let (steady, level) = finish_template(acc, note);
    Some(NoteAnalysis { steady, attack, level, attack_levels, onset_frame: f0 })
}

/// Analyse a rendered note that starts at t = 0.
pub fn analyze(sr: f32, a4: f32, audio: &[f32], note: u8) -> NoteAnalysis {
    let pad = (sr * 0.05) as usize;
    let mut padded = vec![0.0f32; pad];
    padded.extend_from_slice(audio);
    analyze_recording(sr, a4, &padded, note, None).unwrap_or_else(|| {
        let nb = n_log_bins();
        NoteAnalysis { steady: vec![0.0; nb], attack: vec![vec![0.0; nb]; ATTACK_FRAMES], level: 1e-6, attack_levels: vec![1e-6; ATTACK_FRAMES], onset_frame: 0 }
    })
}
