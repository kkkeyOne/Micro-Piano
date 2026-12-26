//! Input monitoring: whatever arrives on the microphone / line input is played on the
//! output device too. A keyboard connected by cable mutes its own speakers, so without
//! this the player hears nothing (calibration, playing along in a game).
//!
//! The input callback writes into a lock-free ring, the output callback reads it,
//! resampling if the two devices run at different rates and keeping the delay short.

use parking_lot::{Mutex, MutexGuard};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;

pub struct Monitor {
    enabled: AtomicBool,
    gain: AtomicU32,
    in_sr: AtomicU32,
    prod: Mutex<rtrb::Producer<f32>>,
    cons: Mutex<rtrb::Consumer<f32>>,
}

impl Monitor {
    pub fn new() -> Arc<Self> {
        let (prod, cons) = rtrb::RingBuffer::new(1 << 16);
        Arc::new(Monitor {
            enabled: AtomicBool::new(false),
            gain: AtomicU32::new(0.8f32.to_bits()),
            in_sr: AtomicU32::new(48000),
            prod: Mutex::new(prod),
            cons: Mutex::new(cons),
        })
    }

    pub fn set(&self, enabled: bool, gain: f32) {
        self.gain.store(gain.clamp(0.0, 2.0).to_bits(), Ordering::Relaxed);
        self.enabled.store(enabled, Ordering::Relaxed);
    }

    pub fn set_input_rate(&self, sr: u32) {
        self.in_sr.store(sr.max(1), Ordering::Relaxed);
    }

    /// For the input callback: the ring to push into, if monitoring is on.
    #[inline]
    pub fn writer(&self) -> Option<MutexGuard<'_, rtrb::Producer<f32>>> {
        if !self.enabled.load(Ordering::Relaxed) {
            return None;
        }
        self.prod.try_lock()
    }
}

/// Output-side state (lives in the output callback).
pub struct MonitorReader {
    mon: Arc<Monitor>,
    out_sr: f64,
    pos: f64,
    a: f32,
    b: f32,
    primed: bool,
}

impl MonitorReader {
    pub fn new(mon: Arc<Monitor>, out_sr: u32) -> Self {
        MonitorReader { mon, out_sr: out_sr.max(1) as f64, pos: 1.0, a: 0.0, b: 0.0, primed: false }
    }

    /// Mix the monitored input into an interleaved output buffer.
    pub fn mix(&mut self, out: &mut [f32], channels: usize) {
        let Some(mut c) = self.mon.cons.try_lock() else { return };
        let avail = c.slots();
        if !self.mon.enabled.load(Ordering::Relaxed) {
            if avail > 0 {
                if let Ok(ch) = c.read_chunk(avail) {
                    ch.commit_all();
                }
            }
            self.primed = false;
            return;
        }
        let in_sr = self.mon.in_sr.load(Ordering::Relaxed) as f64;
        let gain = f32::from_bits(self.mon.gain.load(Ordering::Relaxed));
        let ch = channels.max(1);
        let frames = out.len() / ch;
        let ratio = in_sr / self.out_sr;
        // Keep a small cushion (one buffer + ~8 ms) so the two clocks never collide, and
        // drop anything beyond it: the delay stays as short as the devices allow.
        let need = (frames as f64 * ratio).ceil() as usize + 2;
        let target = need + (0.008 * in_sr) as usize;
        let max_keep = target + (0.025 * in_sr) as usize;
        let mut avail = avail;
        if avail > max_keep {
            let skip = avail - target;
            if let Ok(chunk) = c.read_chunk(skip) {
                chunk.commit_all();
            }
            avail = target;
        }
        if !self.primed {
            if avail < target {
                return;
            }
            self.primed = true;
        }
        // nudge the rate by the fill level to follow clock drift between the devices
        let err = (avail as f64 - target as f64) / target.max(1) as f64;
        let step = ratio * (1.0 + (err * 0.004).clamp(-0.004, 0.004));
        for f in 0..frames {
            while self.pos >= 1.0 {
                match c.pop() {
                    Ok(x) => {
                        self.a = self.b;
                        self.b = x;
                        self.pos -= 1.0;
                    }
                    Err(_) => {
                        // ran dry: wait for a fresh cushion before playing again
                        self.primed = false;
                        return;
                    }
                }
            }
            let s = (self.a + (self.b - self.a) * self.pos as f32) * gain;
            self.pos += step;
            for o in &mut out[f * ch..(f + 1) * ch] {
                *o += s;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Input at 48 kHz, output at 44.1 kHz stereo in 256-frame blocks: after priming the
    /// output must carry the tone continuously, with the delay staying short.
    #[test]
    fn passes_audio_across_rates() {
        let mon = Monitor::new();
        mon.set(true, 1.0);
        mon.set_input_rate(48000);
        let mut rd = MonitorReader::new(mon.clone(), 44100);
        let mut phase = 0.0f32;
        let mut silent_blocks_after_start = 0;
        let mut started = false;
        for _ in 0..400 {
            // input callback: 240 samples (5 ms)
            {
                let mut w = mon.writer().unwrap();
                for _ in 0..240 {
                    phase += 2.0 * std::f32::consts::PI * 440.0 / 48000.0;
                    let _ = w.push(0.5 * phase.sin());
                }
            }
            // output callback: 220 frames x 2 ch (~5 ms)
            let mut out = vec![0.0f32; 440];
            rd.mix(&mut out, 2);
            let peak = out.iter().fold(0.0f32, |m, x| m.max(x.abs()));
            if peak > 0.3 {
                started = true;
            } else if started {
                silent_blocks_after_start += 1;
            }
            assert_eq!(out[0], out[1], "mono to both channels");
        }
        assert!(started, "monitor never produced sound");
        assert!(silent_blocks_after_start <= 2, "dropouts: {silent_blocks_after_start}");
        let backlog = mon.cons.lock().slots();
        assert!(backlog < 48000 / 20, "delay grew to {backlog} samples");
        // switching off silences the output and drains the ring
        mon.set(false, 1.0);
        let mut out = vec![0.0f32; 440];
        rd.mix(&mut out, 2);
        assert!(out.iter().all(|x| *x == 0.0));
        assert!(mon.writer().is_none());
    }
}
