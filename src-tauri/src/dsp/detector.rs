//! Real-time polyphonic note detector.
//!
//! Every hop (~5 ms) the log spectrum is decomposed into a non-negative mix of the key
//! templates plus a few broadband noise templates (supervised NMF, KL divergence,
//! warm-started from the previous frame). Right after an onset, onset-synchronous attack
//! templates join the decomposition. Per-key activations are tracked with onset / release
//! / re-strike logic and rejection of harmonic, sub-harmonic and neighbour-key ghosts.

use serde::{Deserialize, Serialize};

use super::spectrum::{bin_midi, midi_bin, LogSpectrum, MIDI_HI, MIDI_LO};
use super::templates::{normalize, OnsetTracker, Templates, ATTACK_FRAMES, REF_VEL};
use crate::notes::{NOTE_MAX, NOTE_MIN, NUM_KEYS};

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DetectorParams {
    /// 0..1, higher = picks up quieter notes.
    pub sensitivity: f32,
    /// A note must reach this fraction of the loudest note to count.
    pub rel_threshold: f32,
    /// NMF sparsity penalty (suppresses ghost notes).
    pub sparsity: f32,
    /// A note sitting on a harmonic of a louder note must reach this fraction of it.
    pub harmonic_reject: f32,
    /// Frames a new note must persist before it is reported (1 frame ≈ 5.3 ms).
    pub confirm_frames: u32,
    /// After a note starts, re-strikes of the same key are ignored for this long.
    pub echo_guard_ms: f32,
    pub note_lo: u8,
    pub note_hi: u8,
    pub max_poly: usize,
    /// Tuning reference.
    pub a4: f32,
    /// Re-strike of a ringing key: minimum share explained by its attack templates.
    pub restrike_share: f32,
    /// Filter against speech and household noise: 0 = off, 1 = normal, 2 = strict.
    pub voice_filter: u8,
}

impl Default for DetectorParams {
    fn default() -> Self {
        DetectorParams {
            sensitivity: 0.55,
            rel_threshold: 0.2,
            sparsity: 0.35,
            harmonic_reject: 0.4,
            confirm_frames: 3,
            echo_guard_ms: 100.0,
            note_lo: NOTE_MIN,
            note_hi: NOTE_MAX,
            max_poly: 12,
            a4: 440.0,
            restrike_share: 0.4,
            voice_filter: 1,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DetEvent {
    On { note: u8, vel: u8, t: f64 },
    Off { note: u8, t: f64 },
}

#[derive(Clone, Default)]
struct NoteState {
    on: bool,
    on_frame: u64,
    peak: f32,
    below: u32,
    above: u32,
    guard_until: u64,
    suppress_until: u64,
    defer: u32,
    restruck_onset: u64,
    /// Rejected by the voice/noise filter: may not start until it stops looking like a
    /// new note (so a rejected sound isn't simply re-tried a frame later).
    gated: bool,
}

/// Column-compressed sparse template matrix.
struct Sparse {
    start: Vec<usize>,
    idx: Vec<u32>,
    val: Vec<f32>,
    /// Squared L2 norm of each column.
    nrm2: Vec<f32>,
}

const N_NOISE: usize = 6;
/// Frames (~0.4 s) during which the noise floor is learned directly.
const WARMUP_FRAMES: u64 = 75;
/// How far above the noise-only activation a new note must be.
const NOISE_MARGIN: f32 = 1.2;
/// Minimum peak-to-neighbourhood ratio for a new note.
const TONAL_MIN: f32 = 4.0;
const ITERS: usize = 12;
/// Frames of activation history used for onset detection (~64 ms).
const HIST: usize = 12;
const HARMONIC_OFFSETS: [usize; 6] = [12, 19, 24, 28, 31, 36];
/// A key on a harmonic of a sounding lower key is a ghost if its activation is below the
/// leak that the lower key's overtones explain, times this margin (negative = use the
/// generic `harmonic_reject` ratio only). Off by default: on recordings of a cheap
/// sample-based keyboard (2026-11-22) it recovered a few right-hand notes doubling the
/// bass, but let through more octave ghosts than it recovered. Kept for experiments via
/// MQ_LEAK_CAL / MQ_LEAK_UNCAL.
const LEAK_MARGIN_CAL: f32 = -1.0;
const FUND_HIST: usize = 3;
const LEAK_MARGIN_UNCAL: f32 = -1.0;

// Reasons a key did not start on a frame (see `Detector::why`).
pub const WHY_EARLY: u16 = 1;
pub const WHY_ABS: u16 = 2;
pub const WHY_NOISE: u16 = 4;
pub const WHY_REL: u16 = 8;
pub const WHY_FLAT: u16 = 16;
pub const WHY_TONAL: u16 = 32;
pub const WHY_HARM: u16 = 64;
pub const WHY_OCT_BELOW: u16 = 128;
pub const WHY_SMEAR: u16 = 256;
pub const WHY_DEFER: u16 = 512;
pub const WHY_CONFIRM: u16 = 1024;
pub const WHY_SUPPRESS: u16 = 2048;
/// Only the raised threshold right after an onset blocked it.
pub const WHY_ATTACK_REL: u16 = 4096;
pub const WHY_POLY: u16 = 8192;
/// Key is sounding.
pub const WHY_ON: u16 = 16384;
/// Rejected by the voice / noise filter.
pub const WHY_GATE: u16 = 32768;

pub fn why_names(w: u16) -> String {
    let names = [
        (WHY_EARLY, "early"),
        (WHY_ABS, "abs"),
        (WHY_NOISE, "noise"),
        (WHY_REL, "rel"),
        (WHY_FLAT, "flat"),
        (WHY_TONAL, "tonal"),
        (WHY_HARM, "harm"),
        (WHY_OCT_BELOW, "oct-below"),
        (WHY_SMEAR, "smear"),
        (WHY_DEFER, "defer"),
        (WHY_CONFIRM, "confirm"),
        (WHY_SUPPRESS, "suppress"),
        (WHY_ATTACK_REL, "attack-rel"),
        (WHY_POLY, "poly"),
        (WHY_ON, "on"),
        (WHY_GATE, "voice"),
    ];
    let v: Vec<&str> = names.iter().filter(|(b, _)| w & b != 0).map(|(_, n)| *n).collect();
    if v.is_empty() { "-".into() } else { v.join("+") }
}

pub struct Detector {
    pub params: DetectorParams,
    spec: LogSpectrum,
    nb: usize,
    w: Sparse,
    /// Number of steady template sets per key (1 or 2).
    sets: usize,
    has_attack: bool,
    /// Column index of the first attack / first noise template.
    col_att: usize,
    col_noise: usize,
    /// Activation index of the attack set / noise set.
    h_att: usize,
    h_noise: usize,
    h: Vec<f32>,
    /// (column, activation index) pairs used this frame.
    active_cols: Vec<(u32, u32)>,
    init: Vec<f32>,
    act_onset: Vec<f32>,
    onset_id: u64,
    onset_frame: u64,
    onset: OnsetTracker,
    tau: Option<usize>,
    attack_gain: Vec<f32>,
    act: Vec<f32>,
    v: Vec<f32>,
    vn: Vec<f32>,
    prev: Vec<f32>,
    wh: Vec<f32>,
    ratio: Vec<f32>,
    noise: Vec<f32>,
    quiet: f32,
    hist: Vec<f32>,
    hist_pos: usize,
    states: Vec<NoteState>,
    pending: Vec<f32>,
    frame: u64,
    frame_dt: f64,
    level: Vec<f32>,
    candidates: Vec<(f32, usize)>,
    noise_act: Vec<f32>,
    /// Per key: why it was not started on the last frame (WHY_* bits; debugging/tuning).
    why: Vec<u16>,
    /// Per (key, harmonic offset): how much of a lower key's activation leaks into this
    /// key through the lower key's own overtones, measured on the templates (negative =
    /// unknown, use the generic `harmonic_reject` ratio).
    harm_leak: Vec<f32>,
    /// Energy at each key's fundamental in the cleaned spectrum, last FUND_HIST frames
    /// (ring). Shows a key starting before the decomposition has settled on it.
    fund: Vec<f32>,
    fund_pos: usize,
    key_bin: Vec<usize>,
    leak_margin_cal: f32,
    leak_margin_uncal: f32,
    /// Wait while a lower related key is starting in the spectrum (see `track`).
    fund_defer: bool,
    /// RMS of the last hop.
    pub rms: f32,
    /// Spectral flux of the last hop (onset strength).
    pub flux: f32,
    /// Total (noise-cleaned) spectral energy of the last hop.
    pub energy: f32,
    /// True if an onset fired on the last hop.
    pub onset_fired: bool,
    /// Debug/tuning: when Some, every note-on appends (time, note, features); see `FEAT_NAMES`.
    pub feats: Option<Vec<(f64, u8, [f32; N_FEAT])>>,
    /// Last few cleaned spectra (ring of VN_HIST), for pitch-movement features.
    vn_hist: Vec<f32>,
    vn_pos: usize,
    /// Instantaneous frequency per log bin, last VN_HIST frames (same ring as vn_hist).
    if_hist: Vec<f32>,
    /// Global energy per frame (ring of HIST).
    ehist: [f32; HIST],
    /// flux / energy of the last onset that fired.
    onset_strength: f32,
    /// Pitch drift of the spectral peaks on the last frame (cents over 4 hops, energy
    /// weighted) and its smoothed value. Struck strings hold their pitch, voices glide.
    pub drift: f32,
    pub drift_s: f32,
    /// Share of the drift-weighted energy in peaks that moved more than 15 cents.
    pub glide: f32,
    pub glide_s: f32,
    /// Frame of the last onset (drift ignores the attack that follows it).
    drift_onset: u64,
    /// Like `glide_s` but over every peak 12 dB above the floor (noisy sounds score high).
    pub noisy_s: f32,
    /// Share of the spectrum the decomposition leaves unexplained (last frame).
    fit_err: f32,
    /// Running estimate of the instrument's tuning (cents vs. A4 = params.a4), learned from
    /// confident notes, so a detuned piano isn't mistaken for a voice.
    tune_cents: f32,
}

pub const N_FEAT: usize = 24;
pub const FEAT_NAMES: [&str; N_FEAT] = [
    "rise3", "rise6", "onset_age", "onset_str", "tonal", "rel", "abs", "noise", "att_share", "harm_n", "flat", "e_rise",
    "spread", "fit_err", "noise_share", "pitch_mv", "kjump", "rjump", "fstab", "fdev", "hf", "drift_s", "glide_s", "noisy_s",
];
const VN_HIST: usize = 8;

/// Tuning override for experiments (`MQ_LEAK_CAL=2.5 eval …`).
fn env_f32(name: &str) -> Option<f32> {
    std::env::var(name).ok().and_then(|v| v.parse().ok())
}

pub fn sensitivity_to_abs(s: f32) -> f32 {
    let db = -(28.0 + 46.0 * s.clamp(0.0, 1.0));
    10f32.powf(db / 20.0)
}

fn clean_column(src: Option<&Vec<f32>>, nb: usize) -> Vec<f32> {
    let mut c = match src {
        Some(t) if t.len() == nb => t.clone(),
        _ => vec![0.0; nb],
    };
    let max = c.iter().cloned().fold(0.0f32, f32::max);
    for v in &mut c {
        if *v < max * 0.001 {
            *v = 0.0;
        }
    }
    normalize(&mut c);
    c
}

impl Detector {
    pub fn new(sr: f32, templates: &Templates, params: DetectorParams) -> Self {
        let spec = LogSpectrum::new(sr, params.a4);
        let nb = spec.n_bins;
        let frame_dt = spec.hop as f64 / sr as f64;
        let mut d = Detector {
            params,
            spec,
            nb,
            w: Sparse { start: vec![], idx: vec![], val: vec![], nrm2: vec![] },
            sets: 1,
            has_attack: false,
            col_att: 0,
            col_noise: 0,
            h_att: 0,
            h_noise: 0,
            h: vec![],
            active_cols: Vec::with_capacity(512),
            init: vec![],
            act_onset: vec![0.0; NUM_KEYS],
            onset_id: 0,
            onset_frame: 0,
            onset: OnsetTracker::default(),
            tau: None,
            attack_gain: vec![1.0; ATTACK_FRAMES],
            act: vec![0.0; NUM_KEYS],
            v: vec![0.0; nb],
            vn: vec![0.0; nb],
            prev: vec![0.0; nb],
            wh: vec![0.0; nb],
            ratio: vec![0.0; nb],
            noise: vec![1e-4; nb],
            quiet: 1e-3,
            hist: vec![0.0; NUM_KEYS * HIST],
            hist_pos: 0,
            states: vec![NoteState::default(); NUM_KEYS],
            pending: Vec::with_capacity(4096),
            frame: 0,
            frame_dt,
            level: vec![0.05; NUM_KEYS],
            candidates: Vec::with_capacity(NUM_KEYS),
            noise_act: vec![0.0; NUM_KEYS],
            why: vec![0; NUM_KEYS],
            harm_leak: vec![-1.0; NUM_KEYS * HARMONIC_OFFSETS.len()],
            fund: vec![0.0; NUM_KEYS * FUND_HIST],
            fund_pos: 0,
            key_bin: (0..NUM_KEYS).map(|i| midi_bin(NOTE_MIN as f32 + i as f32)).collect(),
            leak_margin_cal: env_f32("MQ_LEAK_CAL").unwrap_or(LEAK_MARGIN_CAL),
            leak_margin_uncal: env_f32("MQ_LEAK_UNCAL").unwrap_or(LEAK_MARGIN_UNCAL),
            fund_defer: env_f32("MQ_FUND_DEFER").map(|v| v > 0.0).unwrap_or(true),
            rms: 0.0,
            flux: 0.0,
            energy: 0.0,
            onset_fired: false,
            feats: None,
            vn_hist: vec![0.0; nb * VN_HIST],
            if_hist: vec![0.0; nb * VN_HIST],
            vn_pos: 0,
            ehist: [0.0; HIST],
            onset_strength: 0.0,
            fit_err: 0.0,
            tune_cents: 0.0,
            drift: 0.0,
            drift_s: 0.0,
            glide: 0.0,
            glide_s: 0.0,
            drift_onset: 0,
            noisy_s: 0.0,
        };
        d.set_templates(templates);
        d
    }

    pub fn sample_rate(&self) -> f32 {
        self.spec.sr
    }

    pub fn hop(&self) -> usize {
        self.spec.hop
    }

    pub fn frame_dt(&self) -> f64 {
        self.frame_dt
    }

    /// Current detector time in seconds (end of the last processed hop).
    pub fn time(&self) -> f64 {
        self.frame as f64 * self.frame_dt
    }

    pub fn set_templates(&mut self, t: &Templates) {
        let nb = self.nb;
        let has_alt = t.alt.len() == NUM_KEYS;
        self.has_attack = t.attack.len() == ATTACK_FRAMES * NUM_KEYS;
        self.sets = if has_alt { 2 } else { 1 };
        let mut cols: Vec<Vec<f32>> = Vec::new();
        for i in 0..NUM_KEYS {
            cols.push(clean_column(t.notes.get(i), nb));
        }
        if has_alt {
            for i in 0..NUM_KEYS {
                cols.push(clean_column(t.alt.get(i), nb));
            }
        }
        self.col_att = cols.len();
        if self.has_attack {
            for c in &t.attack {
                cols.push(clean_column(Some(c), nb));
            }
        }
        self.col_noise = cols.len();
        // Broadband noise templates: smooth bumps across the log-frequency axis.
        let span = MIDI_HI - MIDI_LO;
        for n in 0..N_NOISE {
            let centre = MIDI_LO + span * (n as f32 + 0.5) / N_NOISE as f32;
            let width = span / N_NOISE as f32 * 0.9;
            let mut c: Vec<f32> = (0..nb)
                .map(|k| {
                    let d = (bin_midi(k) - centre) / width;
                    (-d * d).exp()
                })
                .collect();
            normalize(&mut c);
            cols.push(c);
        }
        self.h_att = NUM_KEYS * self.sets;
        self.h_noise = self.h_att + if self.has_attack { NUM_KEYS } else { 0 };
        self.h = vec![0.0; self.h_noise + N_NOISE];
        self.init = vec![0.0; self.h.len()];
        self.tau = None;
        let mut start = Vec::with_capacity(cols.len() + 1);
        let mut idx = Vec::new();
        let mut val = Vec::new();
        let mut nrm2 = Vec::with_capacity(cols.len());
        for c in &cols {
            nrm2.push(c.iter().map(|x| x * x).sum::<f32>().max(1e-12));
            start.push(idx.len());
            for (k, &v) in c.iter().enumerate() {
                if v > 0.0 {
                    idx.push(k as u32);
                    val.push(v);
                }
            }
        }
        start.push(idx.len());
        self.w = Sparse { start, idx, val, nrm2 };
        if t.level.len() == NUM_KEYS {
            self.level = t.level.iter().map(|l| l.max(1e-5)).collect();
        }
        // Overtone leak between keys: projection of the lower key's fingerprint on the
        // upper key's (both steady sets; the larger one counts).
        let noff = HARMONIC_OFFSETS.len();
        self.harm_leak = vec![-1.0; NUM_KEYS * noff];
        let dot = |a: &[f32], b: &[f32]| a.iter().zip(b).map(|(x, y)| x * y).sum::<f32>();
        for j in 0..NUM_KEYS {
            for (oi, &off) in HARMONIC_OFFSETS.iter().enumerate() {
                if j < off {
                    continue;
                }
                let par = j - off;
                let cal = t.calibrated.get(j).copied().unwrap_or(false) && t.calibrated.get(par).copied().unwrap_or(false);
                let margin = if cal { self.leak_margin_cal } else { self.leak_margin_uncal };
                if margin <= 0.0 {
                    continue;
                }
                let mut c = 0.0f32;
                for set in 0..self.sets {
                    let child = &cols[set * NUM_KEYS + j];
                    let parent = &cols[set * NUM_KEYS + par];
                    let nn = dot(child, child);
                    if nn > 1e-12 {
                        c = c.max(dot(parent, child) / nn);
                    }
                }
                self.harm_leak[j * noff + oi] = c * margin;
            }
        }
        if t.attack_gain.len() == ATTACK_FRAMES {
            self.attack_gain = t.attack_gain.clone();
        }
    }

    /// Ignore new attacks of `note` for `ms` (used to avoid hearing our own output).
    pub fn suppress(&mut self, note: u8, ms: f32) {
        if !(NOTE_MIN..=NOTE_MAX).contains(&note) {
            return;
        }
        let i = (note - NOTE_MIN) as usize;
        let until = self.frame + (ms as f64 / 1000.0 / self.frame_dt) as u64;
        self.states[i].suppress_until = self.states[i].suppress_until.max(until);
    }

    /// Per-key activations (88 values).
    pub fn activations(&self) -> &[f32] {
        &self.act
    }

    /// Activation of a key relative to its reference level (≈1.0 for a firm strike).
    pub fn relative_activation(&self, i: usize) -> f32 {
        self.act[i] / self.level[i]
    }

    /// Noise-subtracted log spectrum of the last hop.
    pub fn spectrum(&self) -> &[f32] {
        &self.vn
    }

    /// Raw log spectrum of the last hop.
    pub fn raw_spectrum(&self) -> &[f32] {
        &self.v
    }

    pub fn noise_floor(&self) -> &[f32] {
        &self.noise
    }

    pub fn set_noise_floor(&mut self, nf: &[f32]) {
        if nf.len() == self.nb {
            for (n, v) in self.noise.iter_mut().zip(nf) {
                *n = v.max(1e-7);
            }
            self.quiet = nf.iter().sum::<f32>().max(1e-6);
        }
    }

    pub fn is_on(&self, note: u8) -> bool {
        (NOTE_MIN..=NOTE_MAX).contains(&note) && self.states[(note - NOTE_MIN) as usize].on
    }

    /// Release all notes (emits Off events for those that were on).
    pub fn release_all(&mut self, out: &mut Vec<DetEvent>) {
        let t = self.time();
        for (i, st) in self.states.iter_mut().enumerate() {
            if st.on {
                st.on = false;
                out.push(DetEvent::Off { note: NOTE_MIN + i as u8, t });
            }
        }
    }

    /// Feed any number of samples; events are appended to `out`.
    pub fn process(&mut self, input: &[f32], out: &mut Vec<DetEvent>) {
        self.pending.extend_from_slice(input);
        let hop = self.spec.hop;
        let pending = std::mem::take(&mut self.pending);
        let mut off = 0;
        while pending.len() - off >= hop {
            self.step(&pending[off..off + hop], out);
            off += hop;
        }
        let mut rest = pending;
        rest.drain(..off);
        self.pending = rest;
    }

    fn step(&mut self, hop: &[f32], out: &mut Vec<DetEvent>) {
        self.frame += 1;
        let t = self.time();
        let mut s = 0.0f32;
        for x in hop {
            s += x * x;
        }
        self.rms = (s / hop.len() as f32).sqrt();
        self.spec.push_and_compute(hop, &mut self.v);

        // Noise floor: tracks quiet levels; may only rise while the room is quiet,
        // so sustained music is never mistaken for noise.
        let e: f32 = self.v.iter().sum();
        // Warm-up: the first ~0.4 s after start learn the room directly, so the
        // detector doesn't spend its first seconds mistaking hum and hiss for notes.
        let warm = self.frame < WARMUP_FRAMES;
        if warm {
            let a = 1.0 / self.frame.max(1) as f32;
            self.quiet += (e - self.quiet) * a.max(0.05);
        } else if e < self.quiet {
            self.quiet += (e - self.quiet) * 0.2;
        } else {
            self.quiet *= 1.002;
        }
        self.quiet = self.quiet.max(1e-7);
        let quiet_now = e < self.quiet * 3.0;
        let mut flux = 0.0f32;
        let mut energy = 0.0f32;
        for k in 0..self.nb {
            let v = self.v[k];
            let n = &mut self.noise[k];
            if warm {
                // running max-ish estimate: hiss fluctuates, keep the upper envelope
                let a = 1.0 / self.frame.max(1) as f32;
                let target = v * 1.25;
                *n = if self.frame <= 1 { target } else { *n + (target - *n) * a.max(0.05) };
            } else if v < *n {
                *n += (v - *n) * 0.15;
            } else if quiet_now {
                *n *= 1.004;
            }
            *n = n.max(1e-7);
            let vn = (v - 1.6 * *n).max(0.0);
            self.vn[k] = vn;
            energy += vn;
            let d = vn - self.prev[k];
            if d > 0.0 {
                flux += d;
            }
            self.prev[k] = vn;
        }
        self.flux = flux;
        self.energy = energy;
        self.vn_pos = (self.vn_pos + 1) % VN_HIST;
        let nb = self.nb;
        self.vn_hist[self.vn_pos * nb..(self.vn_pos + 1) * nb].copy_from_slice(&self.vn);
        self.if_hist[self.vn_pos * nb..(self.vn_pos + 1) * nb].copy_from_slice(&self.spec.inst_hz);
        self.ehist[(self.frame as usize) % HIST] = energy;
        // fundamental energy per key (max over the key's centre bin and its neighbours)
        self.fund_pos = (self.fund_pos + 1) % FUND_HIST;
        let last = self.vn.len() - 1;
        for i in 0..NUM_KEYS {
            let b = self.key_bin[i];
            let e = self.vn[b.saturating_sub(1)].max(self.vn[b]).max(self.vn[(b + 1).min(last)]);
            self.fund[i * FUND_HIST + self.fund_pos] = e;
        }

        // Onset-synchronous attack templates.
        let fired = self.onset.update(flux, energy);
        self.onset_fired = fired && energy > 1e-6;
        if self.onset_fired {
            self.onset_strength = flux / (energy + 1e-9);
            self.drift_onset = self.frame;
        }
        self.update_drift();
        if self.has_attack {
            if self.onset_fired {
                self.tau = Some(0);
            } else if let Some(tau) = self.tau {
                if tau + 1 >= ATTACK_FRAMES {
                    // hand the attack activations over to the steady templates
                    for j in 0..NUM_KEYS {
                        self.h[j] += self.h[self.h_att + j];
                        self.h[self.h_att + j] = 0.0;
                    }
                    self.tau = None;
                } else {
                    self.tau = Some(tau + 1);
                }
            }
        }

        self.nmf(energy);
        for j in 0..NUM_KEYS {
            let mut a = self.h[j];
            if self.sets == 2 {
                a += self.h[NUM_KEYS + j];
            }
            if self.has_attack {
                a += self.h[self.h_att + j];
            }
            self.act[j] = a;
        }
        self.track(t, out);
    }

    fn nmf(&mut self, total: f32) {
        if total < 1e-6 {
            for h in &mut self.h {
                *h *= 0.5;
            }
            return;
        }
        // Columns used this frame.
        self.active_cols.clear();
        for j in 0..NUM_KEYS * self.sets {
            self.active_cols.push((j as u32, j as u32));
        }
        if let Some(tau) = self.tau {
            for j in 0..NUM_KEYS {
                self.active_cols.push(((self.col_att + tau * NUM_KEYS + j) as u32, (self.h_att + j) as u32));
            }
        }
        for n in 0..N_NOISE {
            self.active_cols.push(((self.col_noise + n) as u32, (self.h_noise + n) as u32));
        }
        // Initialisation. Multiplicative updates converge slowly for a column that starts
        // near zero, so every frame each template gets a head start proportional to how
        // well it matches the current spectrum on its own (sharpened least-squares fit),
        // blended with last frame's solution for temporal continuity.
        let mut smax = 0.0f32;
        for &(c, hi) in &self.active_cols {
            let c = c as usize;
            let mut dot = 0.0f32;
            for e in self.w.start[c]..self.w.start[c + 1] {
                dot += self.w.val[e] * self.vn[self.w.idx[e] as usize];
            }
            // cosine-like score: fit scale × match quality
            let s = (dot / self.w.nrm2[c]).max(0.0) * (dot * dot / self.w.nrm2[c]).max(0.0);
            self.init[hi as usize] = s;
            smax = smax.max(s);
        }
        let mut isum = 0.0f32;
        for &(_, hi) in &self.active_cols {
            let x = if smax > 0.0 { self.init[hi as usize] / smax } else { 0.0 };
            let x = x * x * x;
            self.init[hi as usize] = x;
            isum += x;
        }
        let floor = total * 1e-4;
        for &(_, hi) in &self.active_cols {
            let fresh = if isum > 0.0 { self.init[hi as usize] / isum * total } else { 0.0 };
            let h = &mut self.h[hi as usize];
            *h = (0.5 * *h + 0.5 * fresh).max(floor);
        }
        let iters = match self.tau {
            Some(t) if t < 10 => ITERS * 2,
            _ => ITERS,
        };
        // Re-weighted (log) sparsity: with L1-normalised columns a plain L1 penalty only
        // shrinks everything equally. Penalising small activations much more than large
        // ones makes the decomposition prefer a few well-fitting templates.
        let sp = self.params.sparsity.max(0.0);
        let eps = total * 0.02;
        // flat background so near-silent bins are not over-weighted by KL
        let wh_floor = total * 1e-3 / self.nb as f32 + 1e-9;
        for it in 0..iters {
            self.wh.fill(wh_floor);
            for &(c, hi) in &self.active_cols {
                let hj = self.h[hi as usize];
                let c = c as usize;
                for e in self.w.start[c]..self.w.start[c + 1] {
                    self.wh[self.w.idx[e] as usize] += self.w.val[e] * hj;
                }
            }
            for k in 0..self.nb {
                self.ratio[k] = self.vn[k] / self.wh[k];
            }
            if it + 1 == iters {
                let mut err = 0.0f32;
                for k in 0..self.nb {
                    err += (self.vn[k] - self.wh[k]).abs();
                }
                self.fit_err = err / total.max(1e-9);
            }
            for &(c, hi) in &self.active_cols {
                let c = c as usize;
                let mut num = 0.0f32;
                for e in self.w.start[c]..self.w.start[c + 1] {
                    num += self.w.val[e] * self.ratio[self.w.idx[e] as usize];
                }
                let h = &mut self.h[hi as usize];
                let lam = sp * eps / (*h + eps);
                *h *= num / (1.0 + lam);
            }
        }
    }

    fn track(&mut self, t: f64, out: &mut Vec<DetEvent>) {
        if self.frame < WARMUP_FRAMES {
            return;
        }
        let p = &self.params;
        let lo = (p.note_lo.clamp(NOTE_MIN, NOTE_MAX) - NOTE_MIN) as usize;
        let hi = (p.note_hi.clamp(NOTE_MIN, NOTE_MAX) - NOTE_MIN) as usize;
        let thr_abs = sensitivity_to_abs(p.sensitivity);
        // Activation the room noise alone would produce for each key (least-squares fit of
        // the key template to the noise floor). A note must clearly exceed it.
        for j in lo..=hi {
            let mut dot = 0.0f32;
            for e in self.w.start[j]..self.w.start[j + 1] {
                dot += self.w.val[e] * self.noise[self.w.idx[e] as usize];
            }
            self.noise_act[j] = dot / self.w.nrm2[j] * NOISE_MARGIN;
        }
        let mut amax = 0.0f32;
        for j in lo..=hi {
            amax = amax.max(self.act[j]);
        }
        let _thr = thr_abs.max(p.rel_threshold * amax);
        // Relative threshold on level-normalised activations: high keys carry far less
        // spectral energy than bass keys struck equally hard.
        let mut rmax = 0.0f32;
        for j in lo..=hi {
            rmax = rmax.max(self.act[j] / self.level[j]);
        }
        let rel = p.rel_threshold;
        let guard_frames = (p.echo_guard_ms as f64 / 1000.0 / self.frame_dt) as u64;
        let min_frames = (0.03 / self.frame_dt) as u64;
        let confirm = p.confirm_frames.max(1);

        for j in 0..NUM_KEYS {
            self.hist[j * HIST + self.hist_pos] = self.act[j];
        }
        self.hist_pos = (self.hist_pos + 1) % HIST;

        self.candidates.clear();
        let mut active = 0usize;
        let frame = self.frame;
        // The first frames after an onset are mostly hammer noise: too ambiguous to decide.
        // Onset bookkeeping for re-strike detection (independent of attack templates).
        if self.onset_fired {
            self.onset_id += 1;
            self.onset_frame = frame;
            self.act_onset.copy_from_slice(&self.act);
        }
        let onset_tau = if self.onset_id > 0 && frame - self.onset_frame <= 12 { Some(frame - self.onset_frame) } else { None };
        let onset_id = self.onset_id;
        let mut max_grow = 0.0f32;
        if onset_tau.is_some() {
            for j in lo..=hi {
                max_grow = max_grow.max(self.act[j] - self.act_onset[j]);
            }
        }
        let early = matches!(self.tau, Some(t) if t < 3);
        let in_attack = matches!(self.tau, Some(t) if t < 8);
        // ring index of the value two frames ago (hist_pos points past the newest)
        let back2 = (self.hist_pos + HIST - 3) % HIST;
        let fund_now = self.fund_pos;
        let fund_old = (self.fund_pos + 1) % FUND_HIST; // oldest entry = two frames ago
        for j in lo..=hi {
            let a = self.act[j];
            let lev = self.level[j];
            let amin = self.hist[j * HIST..(j + 1) * HIST].iter().cloned().fold(f32::INFINITY, f32::min);
            let act = &self.act;
            let hist = &self.hist;
            let fund = &self.fund;
            let fund_defer = self.fund_defer;
            let st = &mut self.states[j];
            if st.on {
                self.why[j] = WHY_ON;
                st.peak = st.peak.max(a);
                let off_thr = (0.5 * thr_abs).max(0.08 * st.peak);
                if a < off_thr {
                    st.below += 1;
                } else {
                    st.below = 0;
                }
                if st.below >= 3 && frame - st.on_frame >= min_frames {
                    st.on = false;
                    st.above = 0;
                    out.push(DetEvent::Off { note: NOTE_MIN + j as u8, t });
                    continue;
                }
                // Re-strike of a key that is still ringing, tied to a global onset: the key's
                // energy grew clearly above what it had when the onset fired.
                // Share of the activation explained by this key's own attack templates:
                // high for a genuine new strike, low for energy leaking in from other keys.
                let att_share = if self.has_attack { self.h[self.h_att + j] / a.max(1e-9) } else { 1.0 };
                if let Some(tau) = onset_tau {
                    let base = self.act_onset[j];
                    let grow = a - base;
                    if tau >= 2
                        && tau <= 10
                        && st.restruck_onset != onset_id
                        && frame >= st.guard_until
                        && frame >= st.suppress_until
                        && a > thr_abs
                        && a / lev > rel * rmax
                        && a > 1.3 * base
                        && grow > 0.1 * max_grow
                        && grow > 0.5 * thr_abs
                        && att_share > p.restrike_share
                    {
                        st.restruck_onset = onset_id;
                        out.push(DetEvent::Off { note: NOTE_MIN + j as u8, t });
                        st.on = false;
                        self.candidates.push((a, j));
                        continue;
                    }
                }
                active += 1;
                continue;
            }
            let frac = if in_attack { rel.max(0.3) } else { rel };
            // Rising: clearly above its recent minimum, or (for a key whose previous note
            // is still fading out) clearly grown since the last global onset.
            let grown = match onset_tau {
                Some(tau) if (2..=10).contains(&tau) => {
                    let base = self.act_onset[j];
                    let grow = a - base;
                    a > 1.3 * base && grow > 0.1 * max_grow && grow > 0.5 * thr_abs
                }
                _ => false,
            };
            let mut why = 0u16;
            if early {
                why |= WHY_EARLY;
            }
            if a <= thr_abs {
                why |= WHY_ABS;
            }
            if a <= self.noise_act[j] {
                why |= WHY_NOISE;
            }
            if !(a / lev > frac * rmax) {
                why |= WHY_REL;
                if a / lev > rel * rmax {
                    why |= WHY_ATTACK_REL;
                }
            }
            if !(a > 1.6 * amin || grown) {
                why |= WHY_FLAT;
            }
            let mut ok = why == 0;
            if st.gated {
                if ok {
                    ok = false;
                    why |= WHY_GATE;
                } else {
                    st.gated = false;
                }
            }
            // clicks and rustle are flat: a real note stands out from its spectral neighbourhood
            if ok && tonality(&self.vn, NOTE_MIN as usize + j) < TONAL_MIN {
                ok = false;
                why |= WHY_TONAL;
            }
            if ok {
                // ghost on a harmonic of a louder, lower key
                let noff = HARMONIC_OFFSETS.len();
                for (oi, &off) in HARMONIC_OFFSETS.iter().enumerate() {
                    if j < off {
                        continue;
                    }
                    let leak = self.harm_leak[j * noff + oi];
                    let coef = if leak >= 0.0 { (leak * p.harmonic_reject / 0.4).min(p.harmonic_reject) } else { p.harmonic_reject };
                    if act[j - off] * coef > a {
                        ok = false;
                        why |= WHY_HARM;
                        break;
                    }
                }
            }
            // ghost an octave below a much louder key
            if ok && j + 12 < NUM_KEYS && act[j + 12] * p.harmonic_reject * 0.5 > a {
                ok = false;
                why |= WHY_OCT_BELOW;
            }
            // smear onto a neighbouring key
            if ok {
                let l = if j > 0 { act[j - 1] } else { 0.0 };
                let r = if j + 1 < NUM_KEYS { act[j + 1] } else { 0.0 };
                if l.max(r) > 2.5 * a {
                    ok = false;
                    why |= WHY_SMEAR;
                }
            }
            self.why[j] = why;
            // A related key (harmonic parent, neighbour, octave) is still fading in: its
            // final strength decides whether this one is real, so wait a little.
            let mut defer = false;
            if ok && st.defer < 5 {
                let rising = |k: usize| -> bool {
                    let now = act[k];
                    let before = hist[k * HIST + back2];
                    now > 0.25 * a && now > 1.25 * before + 1e-9
                };
                for off in HARMONIC_OFFSETS {
                    if j >= off && rising(j - off) {
                        defer = true;
                        break;
                    }
                }
                // A lower key on an octave / twelfth / two octaves below is just starting
                // in the spectrum (its activation may still be zero): some instruments sound
                // the octave first, so wait until the lower key's strike is sorted out.
                if !defer && fund_defer {
                    let mine = fund[j * FUND_HIST + fund_now];
                    for off in [12usize, 19, 24] {
                        // only keys inside the playable range can be the real note
                        if j < off || j - off < lo {
                            continue;
                        }
                        let k = j - off;
                        let now = fund[k * FUND_HIST + fund_now];
                        let before = fund[k * FUND_HIST + fund_old];
                        if now > 1.6 * before + 1e-9 && now > 0.3 * mine {
                            defer = true;
                            break;
                        }
                    }
                }
                if !defer && ((j > 0 && rising(j - 1)) || (j + 1 < NUM_KEYS && rising(j + 1)) || (j + 12 < NUM_KEYS && rising(j + 12))) {
                    defer = true;
                }
            }
            if defer {
                st.defer += 1;
                self.why[j] |= WHY_DEFER;
                continue;
            }
            if ok {
                st.above += 1;
            } else {
                st.above = 0;
                st.defer = 0;
            }
            let need = if a > 3.0 * thr_abs && a / lev > 0.6 * rmax { confirm.saturating_sub(1).max(1) } else { confirm };
            if st.above >= need && frame >= st.suppress_until {
                self.candidates.push((a, j));
            } else if ok {
                self.why[j] |= if frame < st.suppress_until { WHY_SUPPRESS } else { WHY_CONFIRM };
            }
        }

        if self.candidates.is_empty() {
            return;
        }
        self.candidates.sort_by(|a, b| b.0.partial_cmp(&a.0).unwrap_or(std::cmp::Ordering::Equal));
        let max_poly = self.params.max_poly.max(1);
        let gain = match self.tau {
            Some(tau) => self.attack_gain[tau].max(0.05),
            None => 1.0,
        };
        let cands = std::mem::take(&mut self.candidates);
        for &(a, j) in cands.iter() {
            if active >= max_poly {
                // no more voices: nothing further can start this frame
                self.why[j] |= WHY_POLY;
                continue;
            }
            let mut fv: Option<[f32; N_FEAT]> = None;
            if self.params.voice_filter > 0 {
                let f = self.features(j, a, rmax, thr_abs);
                let thr = if self.params.voice_filter >= 2 { GATE_STRICT } else { GATE_NORMAL };
                if gate_score(&f, self.tune_cents) < thr {
                    let st = &mut self.states[j];
                    st.gated = true;
                    st.above = 0;
                    self.why[j] |= WHY_GATE;
                    continue;
                }
                fv = Some(f);
            }
            self.why[j] = WHY_ON;
            let st = &mut self.states[j];
            st.on = true;
            st.on_frame = frame;
            st.peak = a;
            st.below = 0;
            st.above = 0;
            st.guard_until = frame + guard_frames;
            st.defer = 0;
            active += 1;
            let vel = (REF_VEL as f32 + 38.0 * (a / (self.level[j] * gain)).log10()).clamp(8.0, 127.0) as u8;
            out.push(DetEvent::On { note: NOTE_MIN + j as u8, vel, t });
            if self.feats.is_some() || fv.is_some() {
                let f = fv.unwrap_or_else(|| self.features(j, a, rmax, thr_abs));
                // confident notes teach the tuning estimate
                if f[6] > 10.0 && f[19] > -99.0 {
                    self.tune_cents = (self.tune_cents + (f[19] - self.tune_cents) * 0.05).clamp(-50.0, 50.0);
                }
                if let Some(v) = self.feats.as_mut() {
                    v.push((t, NOTE_MIN + j as u8, f));
                }
            }
        }
        self.candidates = cands;
    }

    fn update_drift(&mut self) {
        let nb = self.nb;
        let now = self.vn_pos * nb;
        let old = ((self.vn_pos + VN_HIST - 4) % VN_HIST) * nb;
        let k0 = midi_bin(55.0);
        let vmax = self.vn[k0..].iter().cloned().fold(0.0f32, f32::max);
        let (mut sw, mut sd, mut sg) = (0.0f32, 0.0f32, 0.0f32);
        let (mut nw, mut ng) = (0.0f32, 0.0f32);
        if vmax > 1e-7 {
            for k in k0.max(1)..nb - 1 {
                let v = self.vn[k];
                if v < 0.05 * vmax || v < self.vn[k - 1] || v <= self.vn[k + 1] || self.v[k] < 4.0 * self.noise[k] {
                    continue;
                }
                let (f1, f0) = (self.if_hist[now + k], self.if_hist[old + k]);
                if f1 <= 0.0 || f0 <= 0.0 {
                    continue;
                }
                let c = (1200.0 * (f1 / f0).log2()).abs().min(100.0);
                // all peaks 12 dB+ above the floor: rustle and hiss have random phase
                nw += v;
                if c > 15.0 {
                    ng += v;
                }
                // clear peaks only (24 dB+): there the phase noise is small and a drift
                // means the pitch really moves (voices)
                if self.v[k] < 16.0 * self.noise[k] {
                    continue;
                }
                sw += v;
                sd += v * c;
                if c > 15.0 {
                    sg += v;
                }
            }
        }
        // Any attack looks like a glide for a few frames (the window still straddles it);
        // only the sound after it says whether pitches hold or wander.
        let attack = self.frame.saturating_sub(self.drift_onset) < 7;
        if nw > 0.0 {
            if !attack {
                self.noisy_s += (ng / nw - self.noisy_s) * 0.05;
            }
        } else {
            self.noisy_s *= 0.995;
        }
        if sw > 0.0 {
            self.drift = sd / sw;
            self.glide = sg / sw;
            if !attack {
                // ~100 ms smoothing, only while something is sounding
                self.drift_s += (self.drift - self.drift_s) * 0.05;
                self.glide_s += (self.glide - self.glide_s) * 0.05;
            }
        } else {
            self.drift = 0.0;
            self.glide = 0.0;
            // silence: forget slowly (pauses between words are short)
            self.drift_s *= 0.995;
            self.glide_s *= 0.995;
        }
    }

    /// Debug features of key `j` starting now (see `FEAT_NAMES`).
    fn features(&self, j: usize, a: f32, rmax: f32, thr_abs: f32) -> [f32; N_FEAT] {
        let back = |k: usize| self.hist[j * HIST + (self.hist_pos + HIST - 1 - k) % HIST];
        let note = NOTE_MIN as usize + j;
        // harmonics standing out from their neighbourhood
        let nb = self.vn.len();
        let mut harm_n = 0.0;
        for h in 1..=8 {
            let m = note as f32 + 12.0 * (h as f32).log2();
            let k = midi_bin(m);
            if k < 5 || k + 5 >= nb {
                continue;
            }
            let peak = self.vn[k - 1].max(self.vn[k]).max(self.vn[k + 1]);
            let l = (self.vn[k - 4] + self.vn[k - 3] + self.vn[k - 2]) / 3.0;
            let r = (self.vn[k + 2] + self.vn[k + 3] + self.vn[k + 4]) / 3.0;
            if peak > 1e-9 && peak > 3.0 * l.min(r) {
                harm_n += 1.0;
            }
        }
        // spectral flatness of the raw spectrum
        let (mut lg, mut ar) = (0.0f64, 0.0f64);
        for &v in &self.v {
            let v = v as f64 + 1e-9;
            lg += v.ln();
            ar += v;
        }
        let flat = ((lg / nb as f64).exp() / (ar / nb as f64)) as f32;
        let e_now = self.energy;
        let e_old = self.ehist[((self.frame as usize) + HIST - 6) % HIST];
        let amax = self.act.iter().cloned().fold(0.0f32, f32::max);
        let spread = self.act.iter().filter(|&&x| x > 0.25 * amax).count() as f32;
        let mut ns = 0.0;
        for n in 0..N_NOISE {
            ns += self.h[self.h_noise + n];
        }
        // pitch movement: centroid of the strongest of the first three partials, now vs 3 frames ago
        let mut best = (0usize, 0.0f32);
        for h in 1..=3 {
            let k = midi_bin(note as f32 + 12.0 * (h as f32).log2());
            if k >= 2 && k + 2 < nb && self.vn[k] > best.1 {
                best = (k, self.vn[k]);
            }
        }
        let centroid = |slot: usize| -> f32 {
            let base = slot * nb;
            let (mut s, mut w) = (0.0f32, 0.0f32);
            for d in -2i32..=2 {
                let k = (best.0 as i32 + d) as usize;
                let v = self.vn_hist[base + k];
                s += v * d as f32;
                w += v;
            }
            if w > 1e-12 { s / w } else { 0.0 }
        };
        let pitch_mv = if best.0 > 0 { (centroid(self.vn_pos) - centroid((self.vn_pos + VN_HIST - 3) % VN_HIST)).abs() } else { 0.0 };
        let slot = |back: usize| (self.vn_pos + VN_HIST - back) % VN_HIST;
        // energy of the key's first partials now vs 3 frames ago (a new strike adds energy;
        // a voice gliding in from a neighbouring key only moves it)
        let partials = |sl: usize| -> f32 {
            let mut e = 0.0;
            for h in 1..=4 {
                let k = midi_bin(note as f32 + 12.0 * (h as f32).log2());
                if k >= 1 && k + 1 < nb {
                    let b = sl * nb;
                    e += self.vn_hist[b + k - 1].max(self.vn_hist[b + k]).max(self.vn_hist[b + k + 1]);
                }
            }
            e
        };
        let kjump = partials(slot(0)) / partials(slot(3)).max(1e-9);
        let fb = self.key_bin[j];
        let region = |sl: usize| -> f32 {
            let b = sl * nb;
            (fb.saturating_sub(6)..(fb + 7).min(nb)).map(|k| self.vn_hist[b + k]).sum()
        };
        let rjump = region(slot(0)) / region(slot(3)).max(1e-9);
        // frequency stability of the strongest partial (cents, over the last 4 frames)
        // and its offset from the tempered pitch
        let mut pk = (0usize, 0.0f32, 1.0f32);
        for h in 1..=6 {
            let m = note as f32 + 12.0 * (h as f32).log2();
            let k = midi_bin(m);
            if k + 1 < nb && self.vn[k] > pk.1 {
                pk = (k, self.vn[k], h as f32);
            }
        }
        let (mut fstab, mut fdev) = (-1.0f32, -100.0f32);
        if pk.1 > 0.0 {
            let target = crate::notes::midi_to_hz(note as f32, self.params.a4) * pk.2;
            let now = self.if_hist[slot(0) * nb + pk.0];
            if now > 0.0 {
                fdev = 1200.0 * (now / target).log2();
                let mut dev = 0.0f32;
                for back in 1..=3 {
                    let f = self.if_hist[slot(back) * nb + pk.0];
                    if f > 0.0 {
                        dev = dev.max((1200.0 * (now / f).log2()).abs());
                    } else {
                        dev = 999.0;
                    }
                }
                fstab = dev;
            }
        }
        // high-frequency noise share (fricatives: s, sh, f) in the last frame: energy above ~3 kHz
        let k_hf = midi_bin(102.0);
        let hf = self.vn[k_hf..].iter().sum::<f32>() / self.energy.max(1e-9);
        let onset_age = if self.onset_id > 0 { (self.frame - self.onset_frame).min(99) as f32 } else { 99.0 };
        let att_share = if self.has_attack && self.tau.is_some() { self.h[self.h_att + j] / a.max(1e-9) } else { -1.0 };
        [
            a / back(3).max(1e-9),
            a / back(6).max(1e-9),
            onset_age,
            self.onset_strength,
            tonality(&self.vn, note),
            (a / self.level[j]) / rmax.max(1e-9),
            a / thr_abs,
            a / self.noise_act[j].max(1e-9),
            att_share,
            harm_n,
            flat,
            e_now / e_old.max(1e-9),
            spread,
            self.fit_err,
            ns / self.energy.max(1e-9),
            pitch_mv,
            kjump,
            rjump,
            fstab,
            fdev,
            hf,
            self.drift_s,
            self.glide_s,
            self.noisy_s,
        ]
    }
}

impl Detector {
    /// Per key: why it did not start on the last frame (`WHY_*` bits, `WHY_ON` if sounding).
    pub fn why(&self) -> &[u16] {
        &self.why
    }

    /// Frames since the last onset while attack templates are active (debug/visuals).
    pub fn attack_frame(&self) -> Option<usize> {
        self.tau
    }
}

impl Detector {
    /// (steady, soft, attack) activations of a key — debugging aid.
    pub fn debug_components(&self, key: usize) -> (f32, f32, f32) {
        let s = self.h[key];
        let a = if self.sets == 2 { self.h[NUM_KEYS + key] } else { 0.0 };
        let t = if self.has_attack { self.h[self.h_att + key] } else { 0.0 };
        (s, a, t)
    }
    pub fn debug_has_attack(&self) -> bool {
        self.has_attack
    }
}

// Voice / noise filter: logistic score over note-on features, fitted with tools/gatefit.py
// on live microphone recordings (2026-11-23): piano renders, the user's keyboard, the
// Windows GS synth (grand, bright, e-piano, electric grand, honky-tonk) against speech
// (TTS, podcasts, interviews), café noise and synthetic rustle / taps / creaks.
// Features: glide, noisy, fit_err, harm_n/8, ln(abs), att, no_att, age/10, ln(rjump),
// hf*5, drift/30, flat, |fdev - tuning|/30.
const GATE_MU: [f32; 13] = [0.4572, 0.5071, 0.4997, 0.4749, 3.1034, 0.4715, 0.2200, 1.5607, 0.2022, 0.3132, 0.8228, 0.4225, 0.6953];
const GATE_SD: [f32; 13] = [0.2198, 0.1996, 0.1390, 0.2666, 1.2252, 0.4571, 0.4142, 1.0902, 0.5448, 0.4188, 0.4093, 0.1049, 0.5528];
const GATE_B: [f32; 13] = [-0.7875, -0.6608, -0.7405, 0.6837, 0.3273, -0.0039, -0.2821, -0.0201, 0.1713, -0.2836, -0.6061, 0.2784, -0.5343];
const GATE_C: f32 = -1.3657;
/// Held-out tests: ~1 % of real notes lost; speech −95 %, rustle −95 %, ghosts −27 %.
const GATE_NORMAL: f32 = -0.7;
/// ~2.5 % of real notes lost; speech −98 %, rustle −98 %, ghosts −39 %.
const GATE_STRICT: f32 = 0.0;

fn gate_score(f: &[f32; N_FEAT], tune_cents: f32) -> f32 {
    let ln = |x: f32| x.max(1e-4).ln();
    let att = f[8];
    let fdev = if f[19] > -99.0 { (f[19] - tune_cents).abs().min(60.0) } else { 60.0 };
    let x = [
        f[22],
        f[23],
        f[13],
        f[9] / 8.0,
        ln(f[6]),
        att.max(0.0),
        if att < 0.0 { 1.0 } else { 0.0 },
        f[2].min(40.0) / 10.0,
        ln(f[17]),
        f[20] * 5.0,
        f[21] / 30.0,
        f[10],
        fdev / 30.0,
    ];
    let mut s = GATE_C;
    for i in 0..13 {
        s += GATE_B[i] * (x[i] - GATE_MU[i]) / GATE_SD[i];
    }
    s
}

/// How strongly a key's fundamental or one of its first harmonics stands out from the
/// neighbouring spectrum (peak / quieter side). ~1 for broadband noise, ≫1 for tones.
fn tonality(vn: &[f32], note: usize) -> f32 {
    use super::spectrum::{midi_bin, BINS_PER_SEMI};
    let nb = vn.len() as i32;
    let near = BINS_PER_SEMI as i32 + 1; // skip ±1 semitone
    let far = BINS_PER_SEMI as i32 * 3 + 1; // look out to ±3 semitones
    let mut best = 0.0f32;
    for h in 1..=3 {
        let m = note as f32 + 12.0 * (h as f32).log2();
        let k = midi_bin(m) as i32;
        if k <= 0 || k >= nb - 1 {
            continue;
        }
        let peak = vn[(k - 1) as usize].max(vn[k as usize]).max(vn[(k + 1) as usize]);
        let side = |from: i32, to: i32| -> f32 {
            let (a, b) = (from.max(0), to.min(nb - 1));
            if a > b {
                return f32::INFINITY;
            }
            let mut s = 0.0;
            for i in a..=b {
                s += vn[i as usize];
            }
            s / (b - a + 1) as f32
        };
        let l = side(k - far, k - near);
        let r = side(k + near, k + far);
        let surround = l.min(r);
        let ratio = peak / (surround + 1e-7);
        best = best.max(ratio);
    }
    best
}
