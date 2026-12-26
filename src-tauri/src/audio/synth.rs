//! Polyphonic sample-based piano. Allocation-free in `render`, safe for audio callbacks.

use std::sync::Arc;

use super::samples::SampleBank;

#[derive(Clone, Copy, Debug)]
pub enum SynthCmd {
    On { note: u8, vel: u8 },
    Off { note: u8 },
    AllOff,
    Volume(f32),
    Sustain(bool),
    /// Extra seconds a note rings after its key is let go («Сустейн» in settings); 0 = off.
    Ring(f32),
    /// Short UI click (metronome / feedback), frequency in Hz.
    Click { hz: f32, gain: f32 },
}

#[derive(Clone, Copy)]
struct Voice {
    active: bool,
    zone: usize,
    pos: f64,
    step: f64,
    gain_l: f32,
    gain_r: f32,
    note: u8,
    held: bool,
    releasing: bool,
    env: f32,
    rel_mul: f32,
    age: u64,
}

impl Default for Voice {
    fn default() -> Self {
        Voice { active: false, zone: 0, pos: 0.0, step: 1.0, gain_l: 0.0, gain_r: 0.0, note: 0, held: false, releasing: false, env: 1.0, rel_mul: 1.0, age: 0 }
    }
}

#[derive(Clone, Copy, Default)]
struct Click {
    active: bool,
    phase: f32,
    inc: f32,
    env: f32,
    gain: f32,
}

pub const MAX_VOICES: usize = 96;

pub struct Synth {
    bank: Option<Arc<SampleBank>>,
    out_sr: f32,
    voices: Vec<Voice>,
    clicks: [Click; 4],
    volume: f32,
    sustain: bool,
    ring: f32,
    age: u64,
}

fn hermite(d: &[i16], pos: f64) -> f32 {
    let i = pos as usize;
    let f = (pos - i as f64) as f32;
    let s = |k: usize| -> f32 { d.get(k).copied().unwrap_or(0) as f32 * (1.0 / 32768.0) };
    let xm1 = if i > 0 { s(i - 1) } else { s(i) };
    let x0 = s(i);
    let x1 = s(i + 1);
    let x2 = s(i + 2);
    let c = (x1 - xm1) * 0.5;
    let v = x0 - x1;
    let w = c + v;
    let a = w + v + (x2 - x0) * 0.5;
    let b = w + a;
    (((a * f) - b) * f + c) * f + x0
}

impl Synth {
    pub fn new(bank: Option<Arc<SampleBank>>, out_sr: f32) -> Self {
        Synth { bank, out_sr, voices: vec![Voice::default(); MAX_VOICES], clicks: [Click::default(); 4], volume: 0.8, sustain: false, ring: 0.0, age: 0 }
    }

    pub fn set_bank(&mut self, bank: Arc<SampleBank>) {
        self.bank = Some(bank);
        for v in &mut self.voices {
            v.active = false;
        }
    }

    pub fn handle(&mut self, cmd: SynthCmd) {
        match cmd {
            SynthCmd::On { note, vel } => self.note_on(note, vel),
            SynthCmd::Off { note } => self.note_off(note),
            SynthCmd::AllOff => {
                for i in 0..self.voices.len() {
                    if self.voices[i].active {
                        self.voices[i].held = false;
                        self.start_release(i, 0.12);
                    }
                }
            }
            SynthCmd::Volume(v) => self.volume = v.clamp(0.0, 1.5),
            SynthCmd::Ring(s) => self.ring = s.clamp(0.0, 12.0),
            SynthCmd::Sustain(on) => {
                self.sustain = on;
                if !on {
                    for i in 0..self.voices.len() {
                        if self.voices[i].active && !self.voices[i].held && !self.voices[i].releasing {
                            let r = release_secs(self.voices[i].note) + self.ring;
                            self.start_release(i, r);
                        }
                    }
                }
            }
            SynthCmd::Click { hz, gain } => {
                if let Some(c) = self.clicks.iter_mut().find(|c| !c.active) {
                    *c = Click { active: true, phase: 0.0, inc: hz / self.out_sr, env: 1.0, gain };
                }
            }
        }
    }

    fn start_release(&mut self, i: usize, secs: f32) {
        let v = &mut self.voices[i];
        v.releasing = true;
        let n = (secs * self.out_sr).max(1.0);
        v.rel_mul = (0.001f32.ln() / n).exp();
    }

    pub fn note_on(&mut self, note: u8, vel: u8) {
        let Some(bank) = self.bank.clone() else { return };
        let Some((zone, layer_vel)) = bank.pick(note, vel.max(1)) else { return };
        // Damp a previous voice of the same key quickly.
        for i in 0..self.voices.len() {
            if self.voices[i].active && self.voices[i].note == note && !self.voices[i].releasing {
                self.voices[i].held = false;
                self.start_release(i, 0.06);
            }
        }
        let slot = match self.voices.iter().position(|v| !v.active) {
            Some(s) => s,
            None => {
                // steal: oldest releasing voice, otherwise the oldest voice
                let mut best = 0;
                let mut best_score = u64::MAX;
                for (i, v) in self.voices.iter().enumerate() {
                    let score = if v.releasing { v.age } else { v.age + (1u64 << 40) };
                    if score < best_score {
                        best_score = score;
                        best = i;
                    }
                }
                best
            }
        };
        let z = &bank.zones[zone];
        let ratio = 2f64.powf((note as f64 - z.root as f64) / 12.0) * bank.sr as f64 / self.out_sr as f64;
        let rel = (vel as f32 / layer_vel).clamp(0.45, 1.7).powf(1.15);
        let g = 0.55 * rel;
        let pan = ((note as f32 - 64.0) / 44.0).clamp(-1.0, 1.0) * 0.3;
        let a = (pan + 1.0) * std::f32::consts::FRAC_PI_4;
        self.age += 1;
        self.voices[slot] = Voice {
            active: true,
            zone,
            pos: 0.0,
            step: ratio,
            gain_l: g * a.cos() * std::f32::consts::SQRT_2,
            gain_r: g * a.sin() * std::f32::consts::SQRT_2,
            note,
            held: true,
            releasing: false,
            env: 1.0,
            rel_mul: 1.0,
            age: self.age,
        };
    }

    pub fn note_off(&mut self, note: u8) {
        for i in 0..self.voices.len() {
            let v = self.voices[i];
            if v.active && v.note == note && v.held {
                self.voices[i].held = false;
                if !self.sustain {
                    self.start_release(i, release_secs(note) + self.ring);
                }
            }
        }
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.active).count()
    }

    /// Render interleaved audio (overwrites `out`).
    pub fn render(&mut self, out: &mut [f32], channels: usize) {
        out.fill(0.0);
        let ch = channels.max(1);
        let frames = out.len() / ch;
        if let Some(bank) = self.bank.as_ref() {
            for v in self.voices.iter_mut() {
                if !v.active {
                    continue;
                }
                let data = &bank.zones[v.zone].data;
                let end = data.len().saturating_sub(3) as f64;
                for f in 0..frames {
                    if v.pos >= end {
                        v.active = false;
                        break;
                    }
                    let s = hermite(data, v.pos) * v.env;
                    v.pos += v.step;
                    if v.releasing {
                        v.env *= v.rel_mul;
                        if v.env < 0.0008 {
                            v.active = false;
                            break;
                        }
                    }
                    if ch == 1 {
                        out[f] += s * (v.gain_l + v.gain_r) * 0.5;
                    } else {
                        out[f * ch] += s * v.gain_l;
                        out[f * ch + 1] += s * v.gain_r;
                    }
                }
            }
        }
        // piano volume applies to the piano only; interface clicks have their own level
        let vol = self.volume;
        if vol != 1.0 {
            for x in out.iter_mut() {
                *x *= vol;
            }
        }
        for c in self.clicks.iter_mut() {
            if !c.active {
                continue;
            }
            let decay = (0.001f32.ln() / (0.05 * self.out_sr)).exp();
            for f in 0..frames {
                let s = (c.phase * std::f32::consts::TAU).sin() * c.env * c.gain;
                c.phase = (c.phase + c.inc).fract();
                c.env *= decay;
                for k in 0..ch.min(2) {
                    out[f * ch + k] += s;
                }
                if c.env < 0.001 {
                    c.active = false;
                    break;
                }
            }
        }
        for x in out.iter_mut() {
            let y = *x;
            // gentle soft clip
            *x = if y.abs() < 0.8 { y } else { y.signum() * (0.8 + 0.2 * ((y.abs() - 0.8) / 0.2).tanh()) };
        }
    }
}

fn release_secs(note: u8) -> f32 {
    // low strings ring a bit longer after the damper falls
    0.22 + ((72.0 - note as f32).max(0.0) / 50.0) * 0.35
}

/// Render a single note offline (mono), used to build default templates.
pub fn render_note(bank: &Arc<SampleBank>, note: u8, vel: u8, secs: f32, sr: f32) -> Vec<f32> {
    let mut s = Synth::new(Some(bank.clone()), sr);
    s.volume = 1.0;
    s.note_on(note, vel);
    let n = (secs * sr) as usize;
    let mut out = vec![0.0f32; n];
    s.render(&mut out, 1);
    out
}
