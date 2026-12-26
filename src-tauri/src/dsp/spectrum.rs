//! Multi-resolution, low-latency log-frequency spectrum.
//!
//! Low notes need long analysis windows to be resolved, high notes do not. We run
//! several FFT sizes in parallel and give every log-frequency bin the shortest window
//! that still resolves it. All windows are *asymmetric*: a long rise from the past and a
//! short fall at the most recent end, so a fresh attack becomes visible after a few
//! milliseconds instead of half a window later.

use realfft::num_complex::Complex;
use realfft::{RealFftPlanner, RealToComplex};
use std::sync::Arc;

use crate::notes::midi_to_hz;

pub const BINS_PER_SEMI: usize = 3;
/// MIDI number of the first log bin centre.
pub const MIDI_LO: f32 = 20.0;
/// MIDI number of the last log bin centre (~6.6 kHz).
pub const MIDI_HI: f32 = 116.0;

pub fn n_log_bins() -> usize {
    ((MIDI_HI - MIDI_LO) * BINS_PER_SEMI as f32).round() as usize + 1
}

pub fn bin_midi(k: usize) -> f32 {
    MIDI_LO + k as f32 / BINS_PER_SEMI as f32
}

/// Index of the log bin closest to a (fractional) MIDI note.
pub fn midi_bin(m: f32) -> usize {
    (((m - MIDI_LO) * BINS_PER_SEMI as f32).round().max(0.0) as usize).min(n_log_bins() - 1)
}

struct LogFilter {
    k: usize,
    j0: usize,
    w: Vec<f32>,
}

struct Band {
    n: usize,
    window: Vec<f32>,
    fft: Arc<dyn RealToComplex<f32>>,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    mag: Vec<f32>,
    filters: Vec<LogFilter>,
    /// FFT bins covered by the filters (phase is tracked only there).
    j_lo: usize,
    j_hi: usize,
    phase: Vec<f32>,
    prev_phase: Vec<f32>,
}

pub struct LogSpectrum {
    pub sr: f32,
    pub hop: usize,
    pub n_bins: usize,
    /// Instantaneous frequency (Hz) of the strongest FFT bin under each log bin, from the
    /// phase advance between hops (phase vocoder). Steady for struck strings, drifting
    /// for voices. 0 until two frames have been seen.
    pub inst_hz: Vec<f32>,
    frames: u64,
    bands: Vec<Band>,
    hist: Vec<f32>,
    n_max: usize,
}

fn asym_window(n: usize, fall: usize) -> Vec<f32> {
    use std::f32::consts::FRAC_PI_2;
    let rise = n - fall;
    let mut w = vec![0.0f32; n];
    for (i, v) in w.iter_mut().take(rise).enumerate() {
        let x = (i as f32 + 0.5) / rise as f32;
        *v = (FRAC_PI_2 * x).sin().powi(2);
    }
    for i in 0..fall {
        let x = (i as f32 + 0.5) / fall as f32;
        w[rise + i] = (FRAC_PI_2 * x).cos().powi(2);
    }
    // Scale so a sinusoid of amplitude A shows a peak magnitude of ~A.
    let s: f32 = w.iter().sum();
    for v in &mut w {
        *v *= 2.0 / s;
    }
    w
}

fn pow2_near(x: f32) -> usize {
    let lo = (x.max(64.0)).log2().floor() as u32;
    let a = 1usize << lo;
    let b = a << 1;
    if (x - a as f32).abs() <= (b as f32 - x).abs() { a } else { b }
}

impl LogSpectrum {
    pub fn new(sr: f32, a4: f32) -> Self {
        let scale = sr / 48000.0;
        let hop = ((256.0 * scale).round() as usize).max(64);
        // (lowest Hz, highest Hz, window size at 48 kHz)
        let specs: [(f32, f32, f32); 4] = [
            (0.0, 200.0, 8192.0),
            (200.0, 400.0, 4096.0),
            (400.0, 1000.0, 2048.0),
            (1000.0, f32::INFINITY, 1024.0),
        ];
        let n_bins = n_log_bins();
        let mut planner = RealFftPlanner::<f32>::new();
        let mut bands = Vec::new();
        let mut n_max = 0;
        for (lo, hi, n48) in specs {
            let n = pow2_near(n48 * scale);
            n_max = n_max.max(n);
            let fft = planner.plan_fft_forward(n);
            let input = fft.make_input_vec();
            let output = fft.make_output_vec();
            let scratch = fft.make_scratch_vec();
            let df = sr / n as f32;
            let n_half = n / 2 + 1;
            let mut filters = Vec::new();
            for k in 0..n_bins {
                let fk = midi_to_hz(bin_midi(k), a4);
                if fk < lo || fk >= hi || fk >= sr * 0.45 {
                    continue;
                }
                let hw_log = fk * (2f32.powf(1.0 / (12.0 * BINS_PER_SEMI as f32)) - 1.0);
                let hw = hw_log.max(df);
                let j_lo = ((fk - hw) / df).floor().max(0.0) as usize;
                let j_hi = (((fk + hw) / df).ceil() as usize).min(n_half - 1);
                let mut w = Vec::with_capacity(j_hi - j_lo + 1);
                for j in j_lo..=j_hi {
                    let fj = j as f32 * df;
                    w.push((1.0 - (fj - fk).abs() / hw).max(0.0));
                }
                filters.push(LogFilter { k, j0: j_lo, w });
            }
            let j_lo = filters.iter().map(|f| f.j0).min().unwrap_or(0);
            let j_hi = filters.iter().map(|f| f.j0 + f.w.len()).max().unwrap_or(0).min(n_half);
            bands.push(Band {
                n,
                window: asym_window(n, n / 8),
                fft,
                input,
                output,
                scratch,
                mag: vec![0.0; n_half],
                filters,
                j_lo,
                j_hi,
                phase: vec![0.0; n_half],
                prev_phase: vec![0.0; n_half],
            });
        }
        LogSpectrum { sr, hop, n_bins, inst_hz: vec![0.0; n_bins], frames: 0, bands, hist: vec![0.0; n_max], n_max }
    }

    /// Seconds of audio covered by the longest window.
    pub fn max_window_secs(&self) -> f32 {
        self.n_max as f32 / self.sr
    }

    pub fn reset(&mut self) {
        self.hist.fill(0.0);
    }

    /// Push exactly `hop` new samples and compute the log spectrum into `out`.
    pub fn push_and_compute(&mut self, hop_samples: &[f32], out: &mut [f32]) {
        let h = hop_samples.len().min(self.n_max);
        self.hist.copy_within(h.., 0);
        let len = self.hist.len();
        self.hist[len - h..].copy_from_slice(&hop_samples[hop_samples.len() - h..]);
        out.fill(0.0);
        self.frames += 1;
        let have_prev = self.frames > 1;
        let hop = h as f32;
        let sr = self.sr;
        for band in &mut self.bands {
            let start = self.n_max - band.n;
            for i in 0..band.n {
                band.input[i] = self.hist[start + i] * band.window[i];
            }
            if band.fft.process_with_scratch(&mut band.input, &mut band.output, &mut band.scratch).is_err() {
                continue;
            }
            for (m, c) in band.mag.iter_mut().zip(band.output.iter()) {
                *m = c.norm();
            }
            std::mem::swap(&mut band.phase, &mut band.prev_phase);
            for j in band.j_lo..band.j_hi {
                let c = band.output[j];
                band.phase[j] = c.im.atan2(c.re);
            }
            let n = band.n as f32;
            for f in &band.filters {
                let mut m = 0.0f32;
                let mut arg = f.j0;
                for (i, w) in f.w.iter().enumerate() {
                    let v = w * band.mag[f.j0 + i];
                    if v > m {
                        m = v;
                        arg = f.j0 + i;
                    }
                }
                out[f.k] = m;
                self.inst_hz[f.k] = if have_prev && m > 0.0 {
                    let expected = std::f32::consts::TAU * arg as f32 * hop / n;
                    let mut d = band.phase[arg] - band.prev_phase[arg] - expected;
                    d -= std::f32::consts::TAU * (d / std::f32::consts::TAU).round();
                    (arg as f32 + d * n / (std::f32::consts::TAU * hop)) * sr / n
                } else {
                    0.0
                };
            }
        }
    }
}
