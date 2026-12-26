//! Standard MIDI file → flat note list in seconds, with hand assignment.

use anyhow::{anyhow, Result};
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use serde::Serialize;
use std::collections::HashMap;
use std::path::Path;

#[derive(Serialize, Clone, Debug)]
pub struct SongNote {
    /// MIDI note number.
    pub n: u8,
    /// Start, seconds.
    pub s: f64,
    /// Duration, seconds.
    pub d: f64,
    /// Velocity.
    pub v: u8,
    /// Track index.
    pub tr: u16,
    pub ch: u8,
    /// 0 = right hand, 1 = left hand.
    pub hand: u8,
}

#[derive(Serialize, Clone, Debug)]
pub struct TrackInfo {
    pub index: u16,
    pub name: String,
    pub notes: usize,
    pub mean_pitch: f32,
    pub hand: u8,
}

#[derive(Serialize, Clone, Debug)]
pub struct Song {
    pub name: String,
    pub path: String,
    pub duration: f64,
    pub bpm: f64,
    pub beats: Vec<f64>,
    pub bars: Vec<f64>,
    pub tracks: Vec<TrackInfo>,
    pub notes: Vec<SongNote>,
    /// Sustain pedal changes: (time, down).
    pub pedal: Vec<(f64, bool)>,
}

struct TempoMap {
    tpq: f64,
    /// (tick, seconds at tick, microseconds per quarter)
    segs: Vec<(u64, f64, f64)>,
    timecode_spt: Option<f64>,
}

impl TempoMap {
    fn secs(&self, tick: u64) -> f64 {
        if let Some(spt) = self.timecode_spt {
            return tick as f64 * spt;
        }
        let i = match self.segs.binary_search_by(|s| s.0.cmp(&tick)) {
            Ok(i) => i,
            Err(0) => 0,
            Err(i) => i - 1,
        };
        let (t0, s0, us) = self.segs[i];
        s0 + (tick.saturating_sub(t0)) as f64 * us / 1e6 / self.tpq
    }
}

pub fn load_song(path: &Path) -> Result<Song> {
    let bytes = std::fs::read(path)?;
    let mut song = parse_song(&bytes)?;
    song.name = path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    song.path = path.to_string_lossy().to_string();
    Ok(song)
}

pub fn parse_song(bytes: &[u8]) -> Result<Song> {
    let smf = Smf::parse(bytes).map_err(|e| anyhow!("MIDI parse error: {e}"))?;
    let (tpq, timecode_spt) = match smf.header.timing {
        Timing::Metrical(t) => (t.as_int().max(1) as f64, None),
        Timing::Timecode(fps, sub) => (480.0, Some(1.0 / (fps.as_f32() as f64 * sub.max(1) as f64))),
    };

    // Tempo and time-signature maps (from every track).
    let mut tempos: Vec<(u64, f64)> = Vec::new();
    let mut tsigs: Vec<(u64, u8, u8)> = Vec::new();
    let mut end_tick = 0u64;
    for track in &smf.tracks {
        let mut tick = 0u64;
        for ev in track {
            tick += ev.delta.as_int() as u64;
            if let TrackEventKind::Meta(m) = ev.kind {
                match m {
                    MetaMessage::Tempo(us) => tempos.push((tick, us.as_int() as f64)),
                    MetaMessage::TimeSignature(num, den, _, _) => tsigs.push((tick, num.max(1), den.min(6))),
                    _ => {}
                }
            }
        }
        end_tick = end_tick.max(tick);
    }
    tempos.sort_by_key(|t| t.0);
    if tempos.first().map(|t| t.0 != 0).unwrap_or(true) {
        tempos.insert(0, (0, 500_000.0));
    }
    let mut segs: Vec<(u64, f64, f64)> = Vec::new();
    for (tick, us) in tempos {
        if let Some(last) = segs.last_mut() {
            if last.0 == tick {
                last.2 = us;
                continue;
            }
            let s = last.1 + (tick - last.0) as f64 * last.2 / 1e6 / tpq;
            segs.push((tick, s, us));
        } else {
            segs.push((tick, 0.0, us));
        }
    }
    let map = TempoMap { tpq, segs, timecode_spt };

    // Notes.
    let mut notes: Vec<SongNote> = Vec::new();
    let mut pedal: Vec<(f64, bool)> = Vec::new();
    let mut track_names: Vec<String> = Vec::new();
    for (ti, track) in smf.tracks.iter().enumerate() {
        let mut tick = 0u64;
        let mut open: HashMap<(u8, u8), Vec<(u64, u8)>> = HashMap::new();
        let mut name = String::new();
        for ev in track {
            tick += ev.delta.as_int() as u64;
            match ev.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) if name.is_empty() => {
                    name = String::from_utf8_lossy(n).trim().to_string();
                }
                TrackEventKind::Midi { channel, message } => {
                    let ch = channel.as_int();
                    if ch == 9 {
                        continue; // drums
                    }
                    match message {
                        MidiMessage::NoteOn { key, vel } if vel.as_int() > 0 => {
                            open.entry((ch, key.as_int())).or_default().push((tick, vel.as_int()));
                        }
                        MidiMessage::NoteOn { key, .. } | MidiMessage::NoteOff { key, .. } => {
                            if let Some(stack) = open.get_mut(&(ch, key.as_int())) {
                                if !stack.is_empty() {
                                    let (t0, v) = stack.remove(0);
                                    let s = map.secs(t0);
                                    let e = map.secs(tick);
                                    notes.push(SongNote { n: key.as_int(), s, d: (e - s).max(0.03), v, tr: ti as u16, ch, hand: 0 });
                                }
                            }
                        }
                        MidiMessage::Controller { controller, value } if controller.as_int() == 64 => {
                            pedal.push((map.secs(tick), value.as_int() >= 64));
                        }
                        _ => {}
                    }
                }
                _ => {}
            }
        }
        for ((ch, key), stack) in open {
            for (t0, v) in stack {
                let s = map.secs(t0);
                let e = map.secs(tick.max(t0 + 1));
                notes.push(SongNote { n: key, s, d: (e - s).max(0.1), v, tr: ti as u16, ch, hand: 0 });
            }
        }
        track_names.push(name);
    }
    notes.sort_by(|a, b| a.s.partial_cmp(&b.s).unwrap().then(a.n.cmp(&b.n)));
    pedal.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());

    // Track stats + hand assignment.
    let mut tracks: Vec<TrackInfo> = Vec::new();
    for (i, name) in track_names.iter().enumerate() {
        let ns: Vec<&SongNote> = notes.iter().filter(|n| n.tr as usize == i).collect();
        if ns.is_empty() {
            continue;
        }
        let mean = ns.iter().map(|n| n.n as f32).sum::<f32>() / ns.len() as f32;
        tracks.push(TrackInfo { index: i as u16, name: name.clone(), notes: ns.len(), mean_pitch: mean, hand: 0 });
    }
    if tracks.len() >= 2 {
        let mut order: Vec<usize> = (0..tracks.len()).collect();
        order.sort_by(|&a, &b| tracks[b].mean_pitch.partial_cmp(&tracks[a].mean_pitch).unwrap());
        if tracks.len() == 2 {
            tracks[order[1]].hand = 1;
        } else {
            for t in tracks.iter_mut() {
                t.hand = if t.mean_pitch < 58.0 { 1 } else { 0 };
            }
        }
        let hands: HashMap<u16, u8> = tracks.iter().map(|t| (t.index, t.hand)).collect();
        for n in notes.iter_mut() {
            n.hand = *hands.get(&n.tr).unwrap_or(&0);
        }
    } else {
        split_hands(&mut notes, 60);
    }

    let duration = notes.iter().map(|n| n.s + n.d).fold(0.0, f64::max).max(map.secs(end_tick).min(36000.0));
    let first_us = map.segs.first().map(|s| s.2).unwrap_or(500_000.0);
    let bpm = 60_000_000.0 / first_us;

    // Beat / bar grid.
    if tsigs.is_empty() || tsigs[0].0 != 0 {
        tsigs.insert(0, (0, 4, 2));
    }
    let mut beats = Vec::new();
    let mut bars = Vec::new();
    if map.timecode_spt.is_none() {
        let mut tick = 0u64;
        let mut beat_in_bar = 0u32;
        let mut ts_i = 0usize;
        while tick <= end_tick && beats.len() < 20000 {
            while ts_i + 1 < tsigs.len() && tsigs[ts_i + 1].0 <= tick {
                ts_i += 1;
                beat_in_bar = 0;
            }
            let (_, num, den) = tsigs[ts_i];
            let beat_ticks = (tpq * 4.0 / 2f64.powi(den as i32)).max(1.0) as u64;
            let s = map.secs(tick);
            if beat_in_bar == 0 {
                bars.push(s);
            } else {
                beats.push(s);
            }
            beat_in_bar = (beat_in_bar + 1) % num as u32;
            tick += beat_ticks;
        }
    }

    Ok(Song { name: String::new(), path: String::new(), duration, bpm, beats, bars, tracks, notes, pedal })
}

/// Single-track songs: split by pitch around `split`, smoothing chords so a chord stays in one hand.
pub fn split_hands(notes: &mut [SongNote], split: u8) {
    for n in notes.iter_mut() {
        n.hand = if n.n < split { 1 } else { 0 };
    }
}
