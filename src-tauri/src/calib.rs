//! Guided calibration: the user strikes and holds each key, we record its fingerprint.
//!
//! Flow: 2 s of silence (room noise) → for each key: wait for a strike → record ~1.1 s →
//! analyse → quality checks (loudness, pitch plausibility) → next key. Quick mode records
//! every 3rd key and derives the others by shifting neighbouring fingerprints (in the
//! log-frequency domain a semitone is just a shift by `BINS_PER_SEMI` bins).

use serde::Serialize;
use std::collections::{HashMap, VecDeque};

use crate::dsp::spectrum::BINS_PER_SEMI;
use crate::dsp::spectrum::LogSpectrum;
use crate::dsp::templates::{analyze_recording_from, normalize, NoteAnalysis};
use crate::dsp::Templates;
use crate::notes::{note_name, NOTE_MIN, NUM_KEYS};

#[derive(Clone, Debug, serde::Deserialize)]
pub struct CalibSpec {
    pub name: String,
    pub lo: u8,
    pub hi: u8,
    /// 1 = every key, 3 = quick mode.
    pub step: u8,
    /// Optional UI language ("en" | "ru") for status prompts.
    #[serde(default)]
    pub lang: Option<String>,
}

#[derive(Clone, Copy, Debug, serde::Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum CalibAction {
    Retry,
    Accept,
    Skip,
    Back,
    Cancel,
    Finish,
}

#[derive(Clone, Debug, Serialize)]
pub struct CalibUpdate {
    /// "noise" | "waiting" | "capturing" | "review" | "done" | "cancelled"
    pub state: String,
    pub key: Option<u8>,
    pub key_name: String,
    pub index: usize,
    pub total: usize,
    pub recorded: Vec<u8>,
    /// 0..1 progress of the current phase.
    pub progress: f32,
    pub level_db: f32,
    pub message: String,
    /// For "review": the note it sounded like.
    pub heard: Option<u8>,
    /// Background level measured during the silence phase (dBFS).
    pub noise_db: f32,
    /// The input clipped recently (too loud).
    pub clip: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum State {
    Noise,
    Waiting,
    Capturing,
    Review,
    Done,
    Cancelled,
}

pub struct CalibSession {
    pub spec: CalibSpec,
    keys: Vec<u8>,
    idx: usize,
    state: State,
    sr: f32,
    a4: f32,
    noise_acc: Vec<f32>,
    noise_frames: usize,
    noise_rms: f32,
    pub noise_floor: Vec<f32>,
    noise_target: usize,
    pre: VecDeque<f32>,
    pre_len: usize,
    capture: Vec<f32>,
    capture_len: usize,
    arm_after: usize,
    pending: Option<NoteAnalysis>,
    heard: Option<u8>,
    pub results: HashMap<u8, NoteAnalysis>,
    /// Raw audio of every accepted key and of the silence phase, kept so a preset can be
    /// rebuilt later with improved analysis without playing everything again.
    pub raw: HashMap<u8, Vec<f32>>,
    pub noise_audio: Vec<f32>,
    pending_raw: Option<Vec<f32>>,
    rms_hist: VecDeque<f32>,
    clip_until: usize,
    reference: Templates,
    en: bool,
    message: String,
    last_emit: usize,
    samples: usize,
    level_db: f32,
}

impl CalibSession {
    pub fn new(spec: CalibSpec, sr: f32, a4: f32, reference: Templates, n_bins: usize) -> Self {
        let lo = spec.lo.clamp(NOTE_MIN, 108);
        let hi = spec.hi.clamp(lo, 108);
        let step = spec.step.max(1);
        let mut keys: Vec<u8> = (lo..=hi).step_by(step as usize).collect();
        if *keys.last().unwrap_or(&lo) != hi {
            keys.push(hi);
        }
        let en = spec.lang.as_deref() == Some("en");
        let init_msg = if en { "Silence: measuring room noise…" } else { "Тишина: запоминаю шум комнаты…" };
        CalibSession {
            spec: CalibSpec { lo, hi, step, ..spec },
            keys,
            idx: 0,
            state: State::Noise,
            sr,
            a4,
            noise_acc: vec![0.0; n_bins],
            noise_frames: 0,
            noise_rms: 0.0,
            noise_floor: vec![0.0; n_bins],
            noise_target: (2.0 * sr) as usize,
            pre: VecDeque::new(),
            pre_len: (PRE_ROLL_SECS * sr) as usize,
            capture: Vec::new(),
            capture_len: (1.15 * sr) as usize,
            arm_after: 0,
            pending: None,
            heard: None,
            results: HashMap::new(),
            raw: HashMap::new(),
            noise_audio: Vec::new(),
            pending_raw: None,
            rms_hist: VecDeque::new(),
            clip_until: 0,
            reference,
            en,
            message: init_msg.into(),
            last_emit: 0,
            samples: 0,
            level_db: -100.0,
        }
    }

    pub fn is_active(&self) -> bool {
        !matches!(self.state, State::Done | State::Cancelled)
    }

    fn key(&self) -> Option<u8> {
        self.keys.get(self.idx).copied()
    }

    pub fn update(&self) -> CalibUpdate {
        let progress = match self.state {
            State::Noise => (self.noise_frames as f32 * 256.0 / self.noise_target as f32).min(1.0),
            State::Capturing => (self.capture.len() as f32 / self.capture_len as f32).min(1.0),
            _ => 0.0,
        };
        let mut recorded: Vec<u8> = self.results.keys().copied().collect();
        recorded.sort_unstable();
        CalibUpdate {
            state: match self.state {
                State::Noise => "noise",
                State::Waiting => "waiting",
                State::Capturing => "capturing",
                State::Review => "review",
                State::Done => "done",
                State::Cancelled => "cancelled",
            }
            .into(),
            key: self.key(),
            key_name: self.key().map(note_name).unwrap_or_default(),
            index: self.idx,
            total: self.keys.len(),
            recorded,
            progress,
            level_db: self.level_db,
            message: self.message.clone(),
            heard: self.heard,
            noise_db: if self.state == State::Noise { -100.0 } else { 20.0 * self.noise_rms.max(1e-6).log10() },
            clip: self.samples < self.clip_until,
        }
    }

    /// Feed one hop of raw audio plus what the detector saw on it.
    /// Returns an update to show when something changed (or periodically).
    pub fn feed(&mut self, hop: &[f32], onset: bool, rms: f32, raw_spec: &[f32]) -> Option<CalibUpdate> {
        self.samples += hop.len();
        self.level_db = 20.0 * rms.max(1e-6).log10();
        if hop.iter().any(|x| x.abs() > CLIP_LEVEL) {
            self.clip_until = self.samples + self.sr as usize;
        }
        // RMS of the previous ~85 ms, for level-rise detection
        let recent_min = self.rms_hist.iter().cloned().fold(f32::INFINITY, f32::min);
        if self.rms_hist.len() >= 16 {
            self.rms_hist.pop_front();
        }
        self.rms_hist.push_back(rms);
        for &x in hop {
            if self.pre.len() >= self.pre_len {
                self.pre.pop_front();
            }
            self.pre.push_back(x);
        }
        let mut changed = false;
        match self.state {
            State::Noise => {
                self.noise_audio.extend_from_slice(hop);
                for (a, v) in self.noise_acc.iter_mut().zip(raw_spec) {
                    *a += v;
                }
                self.noise_frames += 1;
                self.noise_rms += rms * rms;
                if self.noise_frames * hop.len() >= self.noise_target {
                    let n = self.noise_frames as f32;
                    for (f, a) in self.noise_floor.iter_mut().zip(&self.noise_acc) {
                        *f = a / n;
                    }
                    self.noise_rms = (self.noise_rms / n).sqrt();
                    self.state = State::Waiting;
                    self.arm_after = self.samples;
                    self.message = self.prompt();
                    changed = true;
                }
            }
            State::Waiting => {
                // Thresholds are relative to the measured background, so a synth turned down
                // to its quietest setting on a line input still triggers. A strike counts if
                // the detector saw an onset, or if the level jumped well above what it was a
                // moment ago (onsets can be missed on very quiet signals).
                let floor = (self.noise_rms * 4.0).max(MIN_RMS);
                let rise = recent_min.is_finite() && rms > 2.5 * recent_min && rms > (self.noise_rms * 6.0).max(MIN_RMS);
                if rms > floor && (onset || rise) && self.samples >= self.arm_after {
                    self.capture.clear();
                    self.capture.extend(self.pre.iter().copied());
                    self.state = State::Capturing;
                    let kn = self.key().map(note_name).unwrap_or_default();
                    self.message = if self.en { format!("Hold {kn}…") } else { format!("Держи {kn}…") };
                    changed = true;
                }
            }
            State::Capturing => {
                self.capture.extend_from_slice(hop);
                if self.capture.len() >= self.capture_len {
                    self.finish_capture();
                    changed = true;
                }
            }
            _ => {}
        }
        if changed || self.samples - self.last_emit > (self.sr * 0.05) as usize {
            self.last_emit = self.samples;
            return Some(self.update());
        }
        None
    }

    fn prompt(&self) -> String {
        match self.key() {
            Some(k) if self.en => format!("Press and hold {} (~1 sec)", note_name(k)),
            Some(k) => format!("Нажми и держи {} (~1 сек)", note_name(k)),
            None if self.en => "All keys recorded".into(),
            None => "Все клавиши записаны".into(),
        }
    }

    fn finish_capture(&mut self) {
        let Some(key) = self.key() else { return };
        let capture = std::mem::take(&mut self.capture);
        let rms = (capture.iter().map(|x| x * x).sum::<f32>() / capture.len().max(1) as f32).sqrt();
        let snr = 20.0 * (rms / self.noise_rms.max(1e-6)).log10();
        if snr < 8.0 {
            self.state = State::Waiting;
            self.arm_after = self.samples + (0.3 * self.sr) as usize;
            self.message = if self.en {
                format!("Too quiet ({snr:.0} dB above noise). Turn up volume or move the mic closer and play {} again", note_name(key))
            } else {
                format!("Слишком тихо ({snr:.0} дБ над шумом). Сделай громче или поднеси микрофон ближе и сыграй {} ещё раз", note_name(key))
            };
            return;
        }
        let Some(a) = analyze_capture(self.sr, self.a4, &capture, key, &self.noise_floor) else {
            self.state = State::Waiting;
            self.arm_after = self.samples + (0.3 * self.sr) as usize;
            self.message = if self.en {
                format!("Missed the strike. Play {} again clearly", note_name(key))
            } else {
                format!("Не поймал удар. Сыграй {} ещё раз, отчётливо", note_name(key))
            };
            return;
        };
        // Pitch plausibility: which reference key does the recording resemble most?
        let heard = self.best_match(&a.steady);
        let ki = key as i32;
        // Cheap keyboards often stretch one sample over several keys, and some zones are
        // dominated by the octave or the twelfth: that is the instrument's timbre, not a
        // wrong key, so harmonic relations are accepted as well as neighbours.
        let plausible = match heard {
            Some(h) => {
                let d = h as i32 - ki;
                d.abs() <= 1 || matches!(d, 12 | 19 | 24 | -12) || self.similarity(&a.steady, key) > 0.8 * self.similarity(&a.steady, h)
            }
            None => true,
        };
        if plausible {
            self.raw.insert(key, capture);
            self.accept(key, a);
        } else {
            self.pending = Some(a);
            self.pending_raw = Some(capture);
            self.heard = heard;
            self.state = State::Review;
            self.message = if self.en {
                format!("Sounded like {}, expected {}. Retry or accept as is?", heard.map(note_name).unwrap_or_default(), note_name(key))
            } else {
                format!(
                    "Похоже, прозвучала {}, а ожидалась {}. Повторить или принять как есть?",
                    heard.map(note_name).unwrap_or_default(),
                    note_name(key)
                )
            };
        }
    }

    fn similarity(&self, s: &[f32], key: u8) -> f32 {
        let i = (key - NOTE_MIN) as usize;
        let Some(t) = self.reference.notes.get(i) else { return 0.0 };
        let dot: f32 = s.iter().zip(t).map(|(a, b)| a * b).sum();
        let na: f32 = s.iter().map(|a| a * a).sum::<f32>().sqrt();
        let nb: f32 = t.iter().map(|a| a * a).sum::<f32>().sqrt();
        dot / (na * nb + 1e-12)
    }

    fn best_match(&self, s: &[f32]) -> Option<u8> {
        let mut best = None;
        let mut bs = -1.0f32;
        for i in 0..NUM_KEYS {
            let k = NOTE_MIN + i as u8;
            let v = self.similarity(s, k);
            if v > bs {
                bs = v;
                best = Some(k);
            }
        }
        best
    }

    fn accept(&mut self, key: u8, a: NoteAnalysis) {
        self.results.insert(key, a);
        self.heard = None;
        self.pending = None;
        self.advance();
    }

    fn advance(&mut self) {
        self.idx += 1;
        // let the previous key ring out a little before listening again
        self.arm_after = self.samples + (0.45 * self.sr) as usize;
        if self.idx >= self.keys.len() {
            self.state = State::Done;
            self.message = if self.en { "Done! Save your preset." } else { "Готово! Сохрани пресет." }.into();
        } else {
            self.state = State::Waiting;
            self.message = self.prompt();
        }
    }

    pub fn action(&mut self, act: CalibAction) -> CalibUpdate {
        match act {
            CalibAction::Retry => {
                self.pending = None;
                self.heard = None;
                if self.state != State::Noise {
                    self.state = State::Waiting;
                    self.arm_after = self.samples + (0.2 * self.sr) as usize;
                    self.message = self.prompt();
                }
            }
            CalibAction::Accept => {
                if let (Some(a), Some(k)) = (self.pending.take(), self.key()) {
                    if let Some(r) = self.pending_raw.take() {
                        self.raw.insert(k, r);
                    }
                    self.accept(k, a);
                }
            }
            CalibAction::Skip => {
                if self.state != State::Noise && self.state != State::Done {
                    self.pending = None;
                    self.heard = None;
                    self.advance();
                }
            }
            CalibAction::Back => {
                if self.idx > 0 && self.state != State::Noise {
                    self.idx -= 1;
                    if let Some(k) = self.key() {
                        self.results.remove(&k);
                        self.raw.remove(&k);
                    }
                    self.pending = None;
                    self.heard = None;
                    self.state = State::Waiting;
                    self.arm_after = self.samples + (0.2 * self.sr) as usize;
                    self.message = self.prompt();
                }
            }
            CalibAction::Cancel => {
                self.state = State::Cancelled;
                self.message = if self.en { "Calibration cancelled" } else { "Калибровка отменена" }.into();
            }
            CalibAction::Finish => {
                self.state = State::Done;
                self.message = if self.en { "Done! Save your preset." } else { "Готово! Сохрани пресет." }.into();
            }
        }
        self.update()
    }

    /// Build the final templates: recorded keys replace the reference, keys in range that
    /// were not recorded are derived from the nearest recorded key.
    pub fn build(&self, base: &Templates) -> Option<Templates> {
        build_templates(base, &self.results, self.spec.lo, self.spec.hi)
    }

    /// Raw recordings for saving next to the preset: (silence, [(key, audio)]).
    pub fn recordings(&self) -> (Vec<f32>, Vec<(u8, Vec<f32>)>) {
        let mut keys: Vec<(u8, Vec<f32>)> = self.raw.iter().map(|(k, v)| (*k, v.clone())).collect();
        keys.sort_by_key(|(k, _)| *k);
        (self.noise_audio.clone(), keys)
    }

    pub fn recorded_count(&self) -> usize {
        self.results.len()
    }
}

/// Seconds of audio kept before the detected strike.
pub const PRE_ROLL_SECS: f32 = 0.25;
/// Sample magnitude treated as clipping.
pub const CLIP_LEVEL: f32 = 0.97;
/// Absolute floor for "something is playing" (about -94 dBFS): only guards against
/// digital silence, the real thresholds are relative to the measured background.
const MIN_RMS: f32 = 2e-5;

/// Analyse one calibration capture (pre-roll + strike). The onset is searched from a
/// little before the point where the strike was detected live.
pub fn analyze_capture(sr: f32, a4: f32, capture: &[f32], key: u8, noise_floor: &[f32]) -> Option<NoteAnalysis> {
    let hop = LogSpectrum::new(sr, a4).hop;
    let trigger = (PRE_ROLL_SECS * sr) as usize / hop;
    analyze_recording_from(sr, a4, capture, key, Some(noise_floor), trigger.saturating_sub(10))
}

/// Mean log spectrum of a stretch of silence (the background the analysis subtracts).
pub fn noise_floor_of(sr: f32, a4: f32, audio: &[f32]) -> Vec<f32> {
    let mut spec = LogSpectrum::new(sr, a4);
    let hop = spec.hop;
    let mut v = vec![0.0f32; spec.n_bins];
    let mut acc = vec![0.0f32; spec.n_bins];
    let mut n = 0usize;
    // skip the first windows: they are still filling up
    let skip = (spec.max_window_secs() * sr) as usize / hop;
    for (i, c) in audio.chunks_exact(hop).enumerate() {
        spec.push_and_compute(c, &mut v);
        if i < skip {
            continue;
        }
        for (a, x) in acc.iter_mut().zip(&v) {
            *a += x;
        }
        n += 1;
    }
    for a in &mut acc {
        *a /= n.max(1) as f32;
    }
    acc
}

/// Final templates: recorded keys replace the reference, keys in range that were not
/// recorded are derived from the nearest recorded key (up to 3 semitones away).
pub fn build_templates(base: &Templates, results: &HashMap<u8, NoteAnalysis>, lo: u8, hi: u8) -> Option<Templates> {
    if results.is_empty() {
        return None;
    }
    let mut t = base.clone();
    let mut recorded: Vec<u8> = results.keys().copied().collect();
    recorded.sort_unstable();
    for key in lo..=hi {
        let i = (key - NOTE_MIN) as usize;
        if let Some(a) = results.get(&key) {
            t.set_key(i, a);
        } else if let Some(&near) = recorded.iter().min_by_key(|&&r| (r as i32 - key as i32).abs()) {
            let d = key as i32 - near as i32;
            if d.abs() <= 3 {
                let a = shift_analysis(&results[&near], d);
                t.set_key(i, &a);
                t.calibrated[i] = false;
            }
        }
    }
    Some(t)
}

fn shift_vec(v: &[f32], bins: i32) -> Vec<f32> {
    let n = v.len() as i32;
    let mut out = vec![0.0f32; v.len()];
    for k in 0..n {
        let src = k - bins;
        if src >= 0 && src < n {
            out[k as usize] = v[src as usize];
        }
    }
    normalize(&mut out);
    out
}

/// Transpose a fingerprint by `semis` semitones.
pub fn shift_analysis(a: &NoteAnalysis, semis: i32) -> NoteAnalysis {
    let bins = semis * BINS_PER_SEMI as i32;
    NoteAnalysis {
        steady: shift_vec(&a.steady, bins),
        attack: a.attack.iter().map(|f| shift_vec(f, bins)).collect(),
        level: a.level,
        attack_levels: a.attack_levels.clone(),
        onset_frame: a.onset_frame,
    }
}
