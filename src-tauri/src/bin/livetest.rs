//! Live acoustic test bench: plays a test signal through a speaker / headphones, records it
//! back through a microphone and scores the note detector on the recording.
//!
//!   livetest devices
//!   livetest stim  <dir> [--seed N]                     build <dir>/stim.wav + truth.csv + segments.csv
//!   livetest play  <dir> --in <mic> --out <speaker> [--gain 0.5] [--name rec]   → <dir>/<name>.wav
//!   livetest level --in <mic> --out <speaker>           short gain sweep, prints mic level
//!   livetest score <dir> [--rec rec] [--profile p.mqtp] [detector options] [-v]
//!
//! The stimulus starts and ends with click trains; each segment is aligned on its own by
//! cross-correlating loudness envelopes, so device latency and clock drift cancel out.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use micro_piano_lib::audio::input::{self, ChannelMode};
use micro_piano_lib::audio::samples::{decode_file, SampleBank};
use micro_piano_lib::audio::synth::{render_note, Synth, SynthCmd};
use micro_piano_lib::audio::wav;
use micro_piano_lib::dsp::{DetEvent, Detector, DetectorParams, Templates};
use micro_piano_lib::midi::file::load_song;
use micro_piano_lib::notes::note_name;

const SR: u32 = 48000;

fn arg<T: std::str::FromStr>(args: &[String], key: &str) -> Option<T> {
    args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok())
}

struct Rng(u64);
impl Rng {
    fn u(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 40) as f32 / (1u64 << 24) as f32
    }
    fn s(&mut self) -> f32 {
        self.u() * 2.0 - 1.0
    }
    fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.u()
    }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[((self.u() * v.len() as f32) as usize).min(v.len() - 1)]
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    match args.get(1).map(|s| s.as_str()) {
        Some("devices") => devices(),
        Some("stim") => stim(&args),
        Some("play") => play(&args),
        Some("level") => level(&args),
        Some("score") => score(&args),
        Some("rec") => rec(&args),
        Some("bg") => bg(&args),
        Some("ref") => refscore(&args),
        Some("gs") => gs(&args),
        Some("loop") => loopback(&args),
        Some("gsscore") => gsscore(&args),
        _ => {
            eprintln!("usage: livetest devices | stim <dir> | play <dir> --in <mic> --out <spk> | level | score <dir>");
            std::process::exit(2);
        }
    }
}

fn devices() {
    let host = cpal::default_host();
    let dn = |d: &cpal::Device| d.description().map(|x| x.name().to_string()).unwrap_or_default();
    println!("default in : {:?}", host.default_input_device().map(|d| dn(&d)));
    println!("default out: {:?}", host.default_output_device().map(|d| dn(&d)));
    for d in host.input_devices().unwrap() {
        let c = d.default_input_config().ok();
        println!("IN  {:50} {:?}", dn(&d), c.map(|c| (c.sample_rate(), c.channels())));
    }
    for d in host.output_devices().unwrap() {
        let c = d.default_output_config().ok();
        println!("OUT {:50} {:?}", dn(&d), c.map(|c| (c.sample_rate(), c.channels())));
    }
}

// ------------------------------------------------------------------ stimulus

struct Stim {
    audio: Vec<f32>,
    /// (start, dur, note) of every note meant to be heard
    truth: Vec<(f64, f64, u8)>,
    /// (name, start, end)
    segs: Vec<(String, f64, f64)>,
}

impl Stim {
    fn t(&self) -> f64 {
        self.audio.len() as f64 / SR as f64
    }
    fn pad(&mut self, secs: f64) {
        let n = (secs * SR as f64) as usize;
        self.audio.extend(std::iter::repeat(0.0).take(n));
    }
    fn mix_at(&mut self, at: f64, x: &[f32], gain: f32) {
        let s = (at * SR as f64) as usize;
        if self.audio.len() < s + x.len() {
            self.audio.resize(s + x.len(), 0.0);
        }
        for (i, v) in x.iter().enumerate() {
            self.audio[s + i] += v * gain;
        }
    }
    fn clicks(&mut self) {
        // three broadband clicks: 0, 0.3, 0.8 s (asymmetric, so alignment can't slip)
        let t0 = self.t();
        for dt in [0.0, 0.3, 0.8] {
            let mut c = vec![0.0f32; 96];
            for (i, v) in c.iter_mut().enumerate() {
                *v = (if i % 2 == 0 { 1.0 } else { -1.0 }) * (-(i as f32) / 12.0).exp();
            }
            self.mix_at(t0 + dt, &c, 0.6);
        }
        self.pad(1.6);
    }
    fn begin(&mut self, name: &str) -> f64 {
        let t = self.t();
        self.segs.push((name.to_string(), t, t));
        t
    }
    fn end(&mut self) {
        let t = self.t();
        if let Some(s) = self.segs.last_mut() {
            s.2 = t;
        }
    }
}

/// The user's own keyboard: one recording per key from a calibration preset.
struct UserKeys {
    keys: HashMap<u8, Vec<f32>>,
}

impl UserKeys {
    fn load(dir: &Path) -> Option<Self> {
        let mut keys = HashMap::new();
        for e in std::fs::read_dir(dir).ok()? {
            let p = e.ok()?.path();
            let Some(n) = p.file_stem().and_then(|s| s.to_str()).and_then(|s| s.parse::<u8>().ok()) else { continue };
            let (sr, mut a) = decode_file(&p).ok()?;
            if sr != SR {
                a = resample(&a, sr, SR);
            }
            // cut at the strike: first sample above 20 % of the peak, minus 3 ms
            let peak = a.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
            let on = a.iter().position(|x| x.abs() > 0.2 * peak).unwrap_or(0).saturating_sub(SR as usize * 3 / 1000);
            let mut a = a[on..].to_vec();
            for v in &mut a {
                *v /= peak;
            }
            keys.insert(n, a);
        }
        if keys.is_empty() { None } else { Some(UserKeys { keys }) }
    }
    /// Note of `dur` seconds (release: 80 ms fade), or None if the key wasn't recorded.
    fn note(&self, n: u8, dur: f64) -> Option<Vec<f32>> {
        let src = self.keys.get(&n)?;
        let len = ((dur * SR as f64) as usize).min(src.len());
        let fade = (0.08 * SR as f64) as usize;
        let mut out: Vec<f32> = src[..len].to_vec();
        let tail = (len + fade).min(src.len());
        for (i, v) in src[len..tail].iter().enumerate() {
            out.push(v * (1.0 - i as f32 / fade as f32));
        }
        Some(out)
    }
}

fn resample(x: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to {
        return x.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let n = (x.len() as f64 / ratio) as usize;
    (0..n)
        .map(|i| {
            let p = i as f64 * ratio;
            let k = p as usize;
            let f = (p - k as f64) as f32;
            let a = x.get(k).copied().unwrap_or(0.0);
            let b = x.get(k + 1).copied().unwrap_or(a);
            a + (b - a) * f
        })
        .collect()
}

fn piano_render(bank: &Arc<SampleBank>, notes: &[(f64, f64, u8, u8)], secs: f64) -> Vec<f32> {
    let total = (secs * SR as f64) as usize;
    let mut evs: Vec<(usize, bool, u8, u8)> = Vec::new();
    for &(s, d, n, v) in notes {
        evs.push(((s * SR as f64) as usize, true, n, v));
        evs.push((((s + d) * SR as f64) as usize, false, n, 0));
    }
    evs.sort_by_key(|e| (e.0, e.1));
    let mut synth = Synth::new(Some(bank.clone()), SR as f32);
    synth.handle(SynthCmd::Volume(0.7));
    let mut audio = vec![0.0f32; total];
    let block = 64;
    let (mut ei, mut pos) = (0, 0);
    let mut tmp = vec![0.0f32; block];
    while pos < total {
        while ei < evs.len() && evs[ei].0 <= pos {
            let (_, on, n, v) = evs[ei];
            if on { synth.note_on(n, v) } else { synth.note_off(n) }
            ei += 1;
        }
        let len = block.min(total - pos);
        synth.render(&mut tmp[..len], 1);
        audio[pos..pos + len].copy_from_slice(&tmp[..len]);
        pos += len;
    }
    audio
}

/// Notes of a MIDI file between `from` and `from + secs`, folded into `lo..=hi`.
fn song_notes(path: &Path, from: f64, secs: f64, lo: u8, hi: u8) -> Vec<(f64, f64, u8, u8)> {
    let song = match load_song(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("skip {}: {e}", path.display());
            return vec![];
        }
    };
    let mut v = Vec::new();
    for n in &song.notes {
        if n.s < from || n.s >= from + secs {
            continue;
        }
        let mut k = n.n as i32;
        while k < lo as i32 {
            k += 12;
        }
        while k > hi as i32 {
            k -= 12;
        }
        v.push((n.s - from, n.d.min(secs - (n.s - from)).max(0.05), k as u8, n.v.max(30)));
    }
    // drop exact duplicates created by folding
    v.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.2.cmp(&b.2)));
    v.dedup_by(|b, a| a.2 == b.2 && (b.0 - a.0).abs() < 0.03);
    v
}

fn read_wav_48k(p: &Path) -> Vec<f32> {
    let (sr, a) = decode_file(p).expect("decode");
    resample(&a, sr, SR)
}

/// Rustle, taps, clicks, breath, a dropped object… (no pitch content meant to be heard)
fn noises(rng: &mut Rng, secs: f64) -> Vec<f32> {
    let n = (secs * SR as f64) as usize;
    let mut out = vec![0.0f32; n];
    let mut t = 0.3;
    while t < secs - 1.0 {
        let s = (t * SR as f64) as usize;
        let kind = (rng.u() * 6.0) as u32;
        let (len, dt) = match kind {
            // paper / clothes rustle: band-passed noise with a jittery envelope
            0 => {
                let len = (rng.range(0.4, 1.5) * SR as f32) as usize;
                let (mut lp, mut lp2) = (0.0f32, 0.0f32);
                let cut = rng.range(0.05, 0.4);
                let mut env = 0.0f32;
                for i in 0..len.min(n - s) {
                    if i % 480 == 0 {
                        env = rng.u().powi(2);
                    }
                    let x = rng.s();
                    lp += (x - lp) * cut;
                    lp2 += (lp - lp2) * 0.02;
                    out[s + i] += (lp - lp2) * env * 0.5;
                }
                (len, rng.range(0.6, 1.2))
            }
            // finger taps / knocks on a table: short damped low resonances
            1 => {
                let count = 2 + (rng.u() * 5.0) as usize;
                let mut at = s;
                for _ in 0..count {
                    let f = rng.range(80.0, 400.0);
                    let d = rng.range(0.01, 0.04);
                    for i in 0..(0.15 * SR as f32) as usize {
                        let tt = i as f32 / SR as f32;
                        if at + i < n {
                            out[at + i] += (2.0 * std::f32::consts::PI * f * tt).sin() * (-tt / d).exp() * 0.5
                                + rng.s() * (-tt / 0.003).exp() * 0.3;
                        }
                    }
                    at += (rng.range(0.1, 0.35) * SR as f32) as usize;
                }
                (at - s, rng.range(0.4, 0.9))
            }
            // keyboard typing / mouse clicks: very short bright clicks
            2 => {
                let count = 5 + (rng.u() * 12.0) as usize;
                let mut at = s;
                for _ in 0..count {
                    let mut hp = 0.0f32;
                    let mut prev = 0.0f32;
                    for i in 0..(0.012 * SR as f32) as usize {
                        let x = rng.s() * (-(i as f32) / (0.002 * SR as f32)).exp();
                        hp = 0.9 * (hp + x - prev);
                        prev = x;
                        if at + i < n {
                            out[at + i] += hp * 0.4;
                        }
                    }
                    at += (rng.range(0.06, 0.22) * SR as f32) as usize;
                }
                (at - s, rng.range(0.4, 0.9))
            }
            // breath / blowing: slow noise swell
            3 => {
                let len = (rng.range(0.8, 1.8) * SR as f32) as usize;
                let mut lp = 0.0f32;
                for i in 0..len.min(n - s) {
                    let e = (std::f32::consts::PI * i as f32 / len as f32).sin().powi(2);
                    lp += (rng.s() - lp) * 0.3;
                    out[s + i] += lp * e * 0.25;
                }
                (len, rng.range(0.5, 1.0))
            }
            // something dropped: thud + rattle
            4 => {
                let len = (0.6 * SR as f32) as usize;
                let f = rng.range(50.0, 120.0);
                for i in 0..len.min(n - s) {
                    let tt = i as f32 / SR as f32;
                    out[s + i] += (2.0 * std::f32::consts::PI * f * tt).sin() * (-tt / 0.06).exp() * 0.6
                        + rng.s() * (-tt / 0.15).exp() * 0.2 * (tt * 37.0).sin().abs();
                }
                (len, rng.range(0.6, 1.0))
            }
            // chair creak: a short gliding squeak (pitched but sliding)
            _ => {
                let len = (rng.range(0.2, 0.6) * SR as f32) as usize;
                let f0 = rng.range(300.0, 900.0);
                let f1 = f0 * rng.range(0.7, 1.4);
                let mut ph = 0.0f32;
                for i in 0..len.min(n - s) {
                    let x = i as f32 / len as f32;
                    let f = f0 + (f1 - f0) * x;
                    ph += 2.0 * std::f32::consts::PI * f / SR as f32;
                    let e = (std::f32::consts::PI * x).sin();
                    // rough, buzzy: rectified sine + jitter
                    out[s + i] += (ph.sin().abs() - 0.6) * e * 0.15 * (1.0 + 0.5 * rng.s());
                }
                (len, rng.range(0.5, 1.0))
            }
        };
        t += len as f64 / SR as f64 + dt as f64;
    }
    out
}

fn stim(args: &[String]) {
    let dir = PathBuf::from(args.get(2).expect("dir"));
    std::fs::create_dir_all(&dir).unwrap();
    let mut rng = Rng(arg(args, "--seed").unwrap_or(7));
    let lo: u8 = arg(args, "--lo").unwrap_or(36);
    let hi: u8 = arg(args, "--hi").unwrap_or(96);
    let keys_dir: String = arg(args, "--keys").expect("--keys <preset _rec dir>");
    let user = UserKeys::load(Path::new(&keys_dir)).expect("user key recordings");
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("samples");
    let bank = Arc::new(SampleBank::load_dir(&samples).unwrap());
    let assets = PathBuf::from(arg::<String>(args, "--assets").expect("--assets dir (voice wavs, midis)"));
    let songs: Vec<String> = std::fs::read_to_string(assets.join("songs.txt")).unwrap_or_default().lines().map(|s| s.to_string()).filter(|s| !s.is_empty()).collect();

    let mut st = Stim { audio: vec![], truth: vec![], segs: vec![] };
    st.pad(3.0); // room noise for the detector to learn
    st.clicks();

    // 1. single notes of the user's keyboard, random walk, varied loudness
    let t0 = st.begin("user_single");
    let mut k = 60i32;
    let mut t = t0 + 0.3;
    for _ in 0..48 {
        k = (k + rng.pick(&[-7, -5, -4, -3, -2, -1, 1, 2, 3, 4, 5, 7, 12, -12])).clamp(lo as i32, hi as i32);
        let d = rng.range(0.18, 0.6) as f64;
        if let Some(a) = user.note(k as u8, d) {
            let g = 10f32.powf(rng.range(-12.0, 0.0) / 20.0);
            st.mix_at(t, &a, 0.5 * g);
            st.truth.push((t, d, k as u8));
        }
        t += d + rng.range(0.05, 0.35) as f64;
    }
    st.audio.resize((t * SR as f64) as usize, 0.0);
    st.pad(1.0);
    st.end();

    // 2. chords of the user's keyboard: bass + triad, octaves, dyads
    let t0 = st.begin("user_chords");
    let mut t = t0 + 0.3;
    for _ in 0..26 {
        let root = rng.range(48.0, 72.0) as i32;
        let shape: &[i32] = rng.pick(&[&[0, 4, 7][..], &[0, 3, 7][..], &[0, 12][..], &[0, 7][..], &[-12, 0, 4, 7][..], &[-12, 0, 3, 7][..], &[0, 5, 9][..], &[0, 4, 7, 12][..], &[-24, -12][..]]);
        let d = rng.range(0.3, 0.9) as f64;
        let g = 10f32.powf(rng.range(-9.0, 0.0) / 20.0);
        for &iv in shape {
            let n = (root + iv).clamp(lo as i32, hi as i32) as u8;
            if st.truth.iter().any(|x| x.0 == t && x.2 == n) {
                continue;
            }
            if let Some(a) = user.note(n, d) {
                // humans don't hit a chord in perfect sync
                let jit = rng.range(0.0, 0.02) as f64;
                st.mix_at(t + jit, &a, 0.35 * g);
                st.truth.push((t + jit, d, n));
            }
        }
        t += d + rng.range(0.1, 0.4) as f64;
    }
    st.audio.resize((t * SR as f64) as usize, 0.0);
    st.pad(1.0);
    st.end();

    // 3. songs: first one played with the user's keyboard, the rest with the built-in piano
    for (si, line) in songs.iter().enumerate() {
        let mut parts = line.split('|');
        let path = parts.next().unwrap().trim();
        let from: f64 = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0.0);
        let secs: f64 = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(30.0);
        let notes = song_notes(Path::new(path), from, secs, lo, hi);
        if notes.is_empty() {
            continue;
        }
        let with_user = si == 0;
        let name = format!("{}{}", if with_user { "user_song_" } else { "song_" }, si);
        let t0 = st.begin(&name) + 0.3;
        if with_user {
            for &(s, d, n, v) in &notes {
                if let Some(a) = user.note(n, d) {
                    let g = 10f32.powf((v as f32 - 100.0) / 60.0);
                    st.mix_at(t0 + s, &a, 0.3 * g);
                    st.truth.push((t0 + s, d, n));
                }
            }
        } else {
            let a = piano_render(&bank, &notes, secs + 1.5);
            st.mix_at(t0, &a, 1.0);
            for &(s, d, n, _) in &notes {
                st.truth.push((t0 + s, d, n));
            }
        }
        st.pad(1.0);
        st.end();
    }

    // 4. voice: no notes should be heard
    for v in ["voice_ru.wav", "voice_en.wav"] {
        let p = assets.join(v);
        if !p.exists() {
            continue;
        }
        let a = read_wav_48k(&p);
        let peak = a.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
        let t0 = st.begin(&format!("voice_{}", &v[6..8]));
        st.mix_at(t0 + 0.3, &a, 0.5 / peak);
        st.pad(1.0);
        st.end();
    }

    // 5. household noise
    let t0 = st.begin("noise");
    let a = noises(&mut rng, 40.0);
    st.mix_at(t0, &a, 1.0);
    st.pad(0.5);
    st.end();

    // 6. talking over the music
    if let (Some(line), true) = (songs.last(), assets.join("voice_ru.wav").exists()) {
        let mut parts = line.split('|');
        let path = parts.next().unwrap().trim();
        let from: f64 = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0.0);
        let notes = song_notes(Path::new(path), from + 30.0, 25.0, lo, hi);
        if !notes.is_empty() {
            let t0 = st.begin("voice_over_piano") + 0.3;
            let a = piano_render(&bank, &notes, 26.5);
            st.mix_at(t0, &a, 1.0);
            for &(s, d, n, _) in &notes {
                st.truth.push((t0 + s, d, n));
            }
            let v = read_wav_48k(&assets.join("voice_ru.wav"));
            let peak = v.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
            let take = v.len().min((24.0 * SR as f64) as usize);
            st.mix_at(t0 + 0.5, &v[..take], 0.35 / peak);
            st.pad(1.0);
            st.end();
        }
    }

    // 7. quiet room
    st.begin("silence");
    st.pad(15.0);
    st.end();
    st.clicks();

    // normalise so the loudest moment sits at -1 dBFS (playback gain is applied later)
    let peak = st.audio.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
    for v in &mut st.audio {
        *v *= 0.89 / peak;
    }
    wav::write(&dir.join("stim.wav"), &st.audio, SR).unwrap();
    let mut csv = String::new();
    for (s, d, n) in &st.truth {
        csv.push_str(&format!("{s:.4},{d:.4},{n}\n"));
    }
    std::fs::write(dir.join("truth.csv"), csv).unwrap();
    let mut csv = String::new();
    for (n, a, b) in &st.segs {
        csv.push_str(&format!("{n},{a:.3},{b:.3}\n"));
    }
    std::fs::write(dir.join("segments.csv"), csv).unwrap();
    println!("stimulus {:.1}s, {} notes, {} segments → {}", st.t(), st.truth.len(), st.segs.len(), dir.display());
    for (n, a, b) in &st.segs {
        println!("  {n:18} {a:7.2} – {b:7.2}");
    }
}

// ------------------------------------------------------------------ play + record

fn find_out(name: &str) -> cpal::Device {
    let host = cpal::default_host();
    for d in host.output_devices().unwrap() {
        if d.description().map(|x| x.name().to_string()).unwrap_or_default() == name {
            return d;
        }
    }
    panic!("output device not found: {name}");
}

/// Plays `audio` (48 kHz mono) on `out` while recording `mic`; returns (mic audio, mic rate).
fn play_record(audio: Arc<Vec<f32>>, mic: &str, out: &str, gain: f32, tail: f32) -> (Vec<f32>, u32) {
    let dev = find_out(out);
    let sup = dev.default_output_config().unwrap();
    let cfg: cpal::StreamConfig = sup.config();
    let osr = cfg.sample_rate;
    let ch = cfg.channels as usize;
    let pos = Arc::new(AtomicUsize::new(0));
    let done = Arc::new(AtomicBool::new(false));
    let step = SR as f64 / osr as f64;
    let (a2, p2, d2) = (audio.clone(), pos.clone(), done.clone());
    let mut frac = 0.0f64;
    let started = Arc::new(AtomicBool::new(false));
    let s2 = started.clone();
    let stream = match sup.sample_format() {
        cpal::SampleFormat::F32 => dev.build_output_stream::<f32, _, _>(
            cfg.clone(),
            move |data: &mut [f32], _| {
                if !s2.load(Ordering::Relaxed) {
                    data.fill(0.0);
                    return;
                }
                for fr in data.chunks_mut(ch) {
                    let i = p2.load(Ordering::Relaxed);
                    let x = if i + 1 < a2.len() {
                        let a = a2[i];
                        let b = a2[i + 1];
                        (a + (b - a) * frac as f32) * gain
                    } else {
                        d2.store(true, Ordering::Relaxed);
                        0.0
                    };
                    for o in fr.iter_mut() {
                        *o = x;
                    }
                    frac += step;
                    let adv = frac as usize;
                    frac -= adv as f64;
                    p2.store(i + adv, Ordering::Relaxed);
                }
            },
            |e| eprintln!("out err {e}"),
            None,
        ),
        f => panic!("output format {f:?} not handled"),
    }
    .unwrap();
    stream.play().unwrap();

    let (prod, mut cons) = rtrb::RingBuffer::<f32>::new(SR as usize * 20);
    let m = input::open_input(Some(mic), prod, ChannelMode::Auto, None).expect("open mic");
    if m.name != mic {
        panic!("mic '{mic}' not found (got '{}')", m.name);
    }
    let msr = m.sr;
    let mut rec = Vec::with_capacity(audio.len() * 2);
    // let both streams settle, then start the playback
    let t0 = Instant::now();
    while t0.elapsed() < Duration::from_millis(500) {
        while let Ok(x) = cons.pop() {
            rec.push(x);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    started.store(true, Ordering::Relaxed);
    let total = audio.len() as f64 / SR as f64;
    let mut last_print = Instant::now();
    let mut done_at: Option<Instant> = None;
    loop {
        while let Ok(x) = cons.pop() {
            rec.push(x);
        }
        if done.load(Ordering::Relaxed) && done_at.is_none() {
            done_at = Some(Instant::now());
        }
        if done_at.is_some_and(|d| d.elapsed().as_secs_f32() > tail) {
            break;
        }
        if last_print.elapsed() > Duration::from_secs(15) {
            last_print = Instant::now();
            eprintln!("  {:.0}/{:.0}s", pos.load(Ordering::Relaxed) as f64 / SR as f64, total);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(stream);
    drop(m);
    (rec, msr)
}

fn play(args: &[String]) {
    let dir = PathBuf::from(args.get(2).expect("dir"));
    let mic: String = arg(args, "--in").expect("--in");
    let out: String = arg(args, "--out").expect("--out");
    let gain: f32 = arg(args, "--gain").unwrap_or(0.5);
    let name: String = arg(args, "--name").unwrap_or("rec".into());
    let stim = read_wav_48k(&dir.join("stim.wav"));
    eprintln!("playing {:.1}s at gain {gain} on '{out}', recording '{mic}'", stim.len() as f32 / SR as f32);
    let (rec, msr) = play_record(Arc::new(stim), &mic, &out, gain, 1.0);
    let rms = (rec.iter().map(|x| x * x).sum::<f32>() / rec.len().max(1) as f32).sqrt();
    let peak = rec.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    eprintln!("recorded {:.1}s @ {msr} Hz, rms {:.1} dBFS, peak {:.1} dBFS", rec.len() as f32 / msr as f32, 20.0 * rms.max(1e-9).log10(), 20.0 * peak.max(1e-9).log10());
    wav::write(&dir.join(format!("{name}.wav")), &rec, msr).unwrap();
    eprintln!("saved {}", dir.join(format!("{name}.wav")).display());
}

fn level(args: &[String]) {
    let mic: String = arg(args, "--in").expect("--in");
    let out: String = arg(args, "--out").expect("--out");
    let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("samples");
    let bank = Arc::new(SampleBank::load_dir(&samples).unwrap());
    // C major arpeggio over 4 octaves, one second of silence first
    let mut notes = Vec::new();
    for (i, n) in [36u8, 48, 52, 55, 60, 64, 67, 72, 76, 79, 84].iter().enumerate() {
        notes.push((1.0 + i as f64 * 0.25, 0.4, *n, 90u8));
    }
    let a = piano_render(&bank, &notes, 4.5);
    let peak = a.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
    let a: Vec<f32> = a.iter().map(|x| x * 0.89 / peak).collect();
    let a = Arc::new(a);
    for g in [0.1f32, 0.3, 0.9] {
        let (rec, msr) = play_record(a.clone(), &mic, &out, g, 0.5);
        let n = rec.len();
        let quiet = &rec[..(msr as usize / 2).min(n)];
        let q = (quiet.iter().map(|x| x * x).sum::<f32>() / quiet.len().max(1) as f32).sqrt();
        let peak = rec.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        // loudest 50 ms window
        let w = msr as usize / 20;
        let mut best = 0.0f32;
        for c in rec.chunks(w) {
            best = best.max((c.iter().map(|x| x * x).sum::<f32>() / c.len() as f32).sqrt());
        }
        println!("gain {g:4}: room {:6.1} dBFS, music rms(max 50ms) {:6.1} dBFS, peak {:6.1} dBFS", 20.0 * q.max(1e-9).log10(), 20.0 * best.max(1e-9).log10(), 20.0 * peak.max(1e-9).log10());
    }
}

/// Record the microphone only (while something else plays, e.g. a video in a browser).
fn rec(args: &[String]) {
    let dir = PathBuf::from(args.get(2).expect("dir"));
    std::fs::create_dir_all(&dir).unwrap();
    let mic: String = arg(args, "--in").expect("--in");
    let secs: f32 = arg(args, "--secs").unwrap_or(60.0);
    let name: String = arg(args, "--name").unwrap_or("bg".into());
    let (prod, mut cons) = rtrb::RingBuffer::<f32>::new(SR as usize * 20);
    let m = input::open_input(Some(&mic), prod, ChannelMode::Auto, None).expect("open mic");
    let msr = m.sr;
    let mut rec = Vec::new();
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f32() < secs {
        while let Ok(x) = cons.pop() {
            rec.push(x);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(m);
    let rms = (rec.iter().map(|x| x * x).sum::<f32>() / rec.len().max(1) as f32).sqrt();
    eprintln!("recorded {:.1}s, rms {:.1} dBFS", rec.len() as f32 / msr as f32, 20.0 * rms.max(1e-9).log10());
    wav::write(&dir.join(format!("{name}.wav")), &rec, msr).unwrap();
}

/// A recording that should contain no notes at all (speech, street, room): every note is false.
fn bg(args: &[String]) {
    let path = PathBuf::from(args.get(2).expect("wav"));
    let (msr, audio) = decode_file(&path).expect("decode");
    let tpl = load_tpl(args, msr);
    let p = params(args);
    let mut det = Detector::new(msr as f32, &tpl, p);
    let dump: Option<String> = arg(args, "--feats");
    if dump.is_some() {
        det.feats = Some(Vec::new());
    }
    let mut evs = Vec::new();
    let frames_out: Option<String> = arg(args, "--frames");
    let mut fr = String::from("t,energy,drift,drift_s,glide,glide_s
");
    for c in audio.chunks(det.hop()) {
        det.process(c, &mut evs);
        if frames_out.is_some() {
            fr.push_str(&format!("{:.4},{:.6},{:.2},{:.2},{:.3},{:.3}
", det.time(), det.energy, det.drift, det.drift_s, det.glide, det.glide_s));
        }
    }
    if let Some(p) = frames_out {
        std::fs::write(p, fr).unwrap();
    }
    let secs = audio.len() as f64 / msr as f64;
    let ons: Vec<(f64, u8)> = evs.iter().filter_map(|e| if let DetEvent::On { note, t, .. } = e { Some((*t, *note)) } else { None }).collect();
    let name = path.file_stem().unwrap().to_string_lossy().to_string();
    println!("{name:24} {:6.1}s  {:5} false notes  {:6.1}/min", secs, ons.len(), ons.len() as f64 / secs * 60.0);
    if let Some(out) = dump {
        let mut rows = String::from("seg,label,t,note");
        for n in micro_piano_lib::dsp::detector::FEAT_NAMES {
            rows.push(',');
            rows.push_str(n);
        }
        rows.push('\n');
        for (t, n, f) in det.feats.take().unwrap_or_default() {
            rows.push_str(&format!("bg_{name},fp_bg,{t:.4},{n}"));
            for v in f {
                rows.push_str(&format!(",{v:.5}"));
            }
            rows.push('\n');
        }
        std::fs::write(out, rows).unwrap();
    }
}

/// A recording of a video whose notes are known from a MIDI file (tutorial videos):
/// finds the time offset, then scores like `score` and can dump features.
fn refscore(args: &[String]) {
    let path = PathBuf::from(args.get(2).expect("wav"));
    let midi: String = arg(args, "--midi").expect("--midi");
    let t0: f64 = arg(args, "--t0").unwrap_or(0.0);
    let span: f64 = arg(args, "--span").unwrap_or(20.0);
    let (msr, audio) = decode_file(&path).expect("decode");
    let tpl = load_tpl(args, msr);
    let p = params(args);
    let mut det = Detector::new(msr as f32, &tpl, p.clone());
    let dump: Option<String> = arg(args, "--feats");
    if dump.is_some() {
        det.feats = Some(Vec::new());
    }
    let mut evs = Vec::new();
    for c in audio.chunks(det.hop()) {
        det.process(c, &mut evs);
    }
    let secs = audio.len() as f64 / msr as f64;
    let ons: Vec<(f64, u8)> = evs.iter().filter_map(|e| if let DetEvent::On { note, t, .. } = e { Some((*t, *note)) } else { None }).collect();
    let song = load_song(Path::new(&midi)).expect("midi");
    // recording time = midi time + off; the video was started at about t0 → off ≈ -t0
    let mut best = (0usize, 0.0f64);
    let mut off = -t0 - span;
    while off <= -t0 + span {
        let mut hits = 0;
        for n in &song.notes {
            let s = n.s + off;
            if s < 0.5 || s > secs - 0.5 {
                continue;
            }
            if ons.iter().any(|&(t, m)| m == n.n && t - s > -0.05 && t - s < 0.15) {
                hits += 1;
            }
        }
        if hits > best.0 {
            best = (hits, off);
        }
        off += 0.01;
    }
    let off = best.1;
    let gt: Vec<(f64, f64, u8)> = song
        .notes
        .iter()
        .map(|n| (n.s + off, n.d, n.n))
        .filter(|x| x.0 > 1.0 && x.0 < secs - 0.5 && x.2 >= p.note_lo && x.2 <= p.note_hi)
        .collect();
    let mut used = vec![false; ons.len()];
    let mut tp = 0;
    for &(s, _, n) in &gt {
        if let Some(i) = ons.iter().enumerate().find(|(i, x)| !used[*i] && x.1 == n && x.0 >= s - 0.04 && x.0 <= s + 0.15).map(|(i, _)| i) {
            used[i] = true;
            tp += 1;
        }
    }
    let name = path.file_stem().unwrap().to_string_lossy().to_string();
    let feats = det.feats.take().unwrap_or_default();
    let fmap: HashMap<(u64, u8), [f32; micro_piano_lib::dsp::detector::N_FEAT]> = feats.iter().map(|(t, n, f)| ((t.to_bits(), *n), *f)).collect();
    let mut rows = String::from("seg,label,t,note");
    for n in micro_piano_lib::dsp::detector::FEAT_NAMES {
        rows.push(',');
        rows.push_str(n);
    }
    rows.push('\n');
    let (mut dup, mut harm, mut neigh, mut other) = (0, 0, 0, 0);
    for (i, &(t, m)) in ons.iter().enumerate() {
        if t < 1.0 || t > secs - 0.5 {
            continue;
        }
        let label = if used[i] {
            "tp"
        } else if gt.iter().any(|&(s, d, n)| n == m && s < t && t < s + d + 0.5) {
            dup += 1;
            "fp_dup"
        } else if gt.iter().any(|&(s, _, n)| (t - s) > -0.05 && (t - s) < 0.25 && [12i32, 19, 24, 28, 31, -12, -19, -24].contains(&(m as i32 - n as i32))) {
            harm += 1;
            "fp_harm"
        } else if gt.iter().any(|&(s, _, n)| (t - s) > -0.05 && (t - s) < 0.25 && (m as i32 - n as i32).abs() <= 2) {
            neigh += 1;
            "fp_neigh"
        } else {
            other += 1;
            "fp_other"
        };
        if let Some(f) = fmap.get(&(t.to_bits(), m)) {
            rows.push_str(&format!("ref_{name},{label},{t:.4},{m}"));
            for v in f {
                rows.push_str(&format!(",{v:.5}"));
            }
            rows.push('\n');
        }
    }
    let fp = dup + harm + neigh + other;
    let pr = tp as f64 / (tp + fp).max(1) as f64;
    let rc = tp as f64 / gt.len().max(1) as f64;
    println!(
        "{name:22} offset {off:+.2}s  notes {} TP {tp} FP {fp} ({dup}/{harm}/{neigh}/{other})  P {pr:.3} R {rc:.3} F1 {:.3}",
        gt.len(),
        2.0 * pr * rc / (pr + rc).max(1e-9)
    );
    if let Some(out) = dump {
        std::fs::write(out, rows).unwrap();
    }
}

/// Play songs on the Windows General-MIDI synth (other pianos, e-pianos, harpsichord…)
/// while recording the microphone. Writes <dir>/<name>.wav + <name>_truth.csv (start,dur,note,program).
fn gs(args: &[String]) {
    use micro_piano_lib::midi::ports;
    let dir = PathBuf::from(args.get(2).expect("dir"));
    std::fs::create_dir_all(&dir).unwrap();
    let mic: String = arg(args, "--in").expect("--in");
    let progs: Vec<u8> = arg::<String>(args, "--programs").unwrap_or("0".into()).split(',').filter_map(|x| x.parse().ok()).collect();
    let seg_secs: f64 = arg(args, "--secs").unwrap_or(25.0);
    let name: String = arg(args, "--name").unwrap_or("gs".into());
    let songs_file: String = arg(args, "--songs").expect("--songs");
    let songs: Vec<String> = std::fs::read_to_string(songs_file).unwrap().lines().map(|s| s.to_string()).filter(|s| !s.is_empty()).collect();
    let port = ports::list_outputs().into_iter().find(|n| n.contains("GS Wavetable")).expect("Microsoft GS Wavetable Synth");
    let mut out = ports::connect_output(&port).expect("connect GS synth");
    // timeline: (time, kind, a, b) kind 0=program 1=on 2=off
    let mut evs: Vec<(f64, u8, u8, u8)> = Vec::new();
    let mut truth = String::new();
    let mut t = 2.0;
    for (i, &pg) in progs.iter().enumerate() {
        let line = &songs[i % songs.len()];
        let mut parts = line.split('|');
        let path = parts.next().unwrap().trim();
        let from: f64 = parts.next().and_then(|s| s.trim().parse().ok()).unwrap_or(0.0);
        let notes = song_notes(Path::new(path), from, seg_secs, 36, 96);
        evs.push((t - 0.5, 0, pg, 0));
        for &(s, d, n, v) in &notes {
            evs.push((t + s, 1, n, v));
            evs.push((t + s + d, 2, n, 0));
            truth.push_str(&format!("{:.4},{:.4},{},{}\n", t + s, d, n, pg as usize * 100 + i));
        }
        t += seg_secs + 2.0;
    }
    evs.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(b.1.cmp(&a.1)));
    std::fs::write(dir.join(format!("{name}_truth.csv")), truth).unwrap();
    let total = t + 1.0;

    let (prod, mut cons) = rtrb::RingBuffer::<f32>::new(SR as usize * 20);
    let m = input::open_input(Some(&mic), prod, ChannelMode::Auto, None).expect("open mic");
    let msr = m.sr;
    let mut rec: Vec<f32> = Vec::new();
    let t0 = Instant::now();
    let mut ei = 0;
    let _ = out.send(&[0xB0, 7, 110]);
    let _ = out.send(&[0xB0, 64, 0]);
    while t0.elapsed().as_secs_f64() < total {
        let now = t0.elapsed().as_secs_f64();
        while ei < evs.len() && evs[ei].0 <= now {
            let (_, k, a, b) = evs[ei];
            let _ = match k {
                0 => out.send(&[0xC0, a]),
                1 => out.send(&[0x90, a, b]),
                _ => out.send(&[0x80, a, 0]),
            };
            ei += 1;
        }
        while let Ok(x) = cons.pop() {
            rec.push(x);
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    let _ = out.send(&[0xB0, 123, 0]);
    drop(m);
    wav::write(&dir.join(format!("{name}.wav")), &rec, msr).unwrap();
    eprintln!("recorded {:.1}s -> {}", rec.len() as f32 / msr as f32, dir.join(format!("{name}.wav")).display());
}

fn gsscore(args: &[String]) {
    let dir = PathBuf::from(args.get(2).expect("dir"));
    let name: String = arg(args, "--name").unwrap_or("gs".into());
    let (msr, audio) = decode_file(&dir.join(format!("{name}.wav"))).expect("decode");
    let truth: Vec<(f64, f64, u8, usize)> = std::fs::read_to_string(dir.join(format!("{name}_truth.csv")))
        .unwrap()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            Some((f.first()?.parse().ok()?, f.get(1)?.parse().ok()?, f.get(2)?.parse().ok()?, f.get(3)?.parse().ok()?))
        })
        .collect();
    let tpl = load_tpl(args, msr);
    let p = params(args);
    let mut det = Detector::new(msr as f32, &tpl, p.clone());
    let dump: Option<String> = arg(args, "--feats");
    if dump.is_some() {
        det.feats = Some(Vec::new());
    }
    let mut evs = Vec::new();
    for c in audio.chunks(det.hop()) {
        det.process(c, &mut evs);
    }
    let ons: Vec<(f64, u8)> = evs.iter().filter_map(|e| if let DetEvent::On { note, t, .. } = e { Some((*t, *note)) } else { None }).collect();
    // latency of the GS synth + audio path
    let mut best = (0usize, 0.0f64);
    let mut off = -0.2;
    while off <= 1.0 {
        let hits = truth.iter().filter(|&&(s, _, n, _)| ons.iter().any(|&(t, m)| m == n && t - (s + off) > -0.05 && t - (s + off) < 0.15)).count();
        if hits > best.0 {
            best = (hits, off);
        }
        off += 0.005;
    }
    let off = best.1;
    eprintln!("synth latency {:.0} ms", off * 1000.0);
    let feats = det.feats.take().unwrap_or_default();
    let fmap: HashMap<(u64, u8), [f32; micro_piano_lib::dsp::detector::N_FEAT]> = feats.iter().map(|(t, n, f)| ((t.to_bits(), *n), *f)).collect();
    let mut rows = String::from("seg,label,t,note");
    for n in micro_piano_lib::dsp::detector::FEAT_NAMES {
        rows.push(',');
        rows.push_str(n);
    }
    rows.push('\n');
    let mut progs: Vec<usize> = truth.iter().map(|x| x.3).collect();
    progs.dedup();
    let (mut atp, mut afp, mut an) = (0, 0, 0);
    for pg in progs {
        let gt: Vec<(f64, f64, u8)> = truth.iter().filter(|x| x.3 == pg).map(|x| (x.0 + off, x.1, x.2)).collect();
        let a = gt.iter().map(|x| x.0).fold(f64::MAX, f64::min) - 0.3;
        let b = gt.iter().map(|x| x.0 + x.1).fold(0.0, f64::max) + 1.0;
        let det: Vec<(f64, u8)> = ons.iter().filter(|o| o.0 >= a && o.0 < b).copied().collect();
        let mut used = vec![false; det.len()];
        let mut tp = 0;
        for &(s, _, n) in &gt {
            if let Some(i) = det.iter().enumerate().find(|(i, x)| !used[*i] && x.1 == n && x.0 >= s - 0.04 && x.0 <= s + 0.15).map(|(i, _)| i) {
                used[i] = true;
                tp += 1;
            }
        }
        let (mut dup, mut harm, mut neigh, mut other) = (0, 0, 0, 0);
        for (i, &(t, m)) in det.iter().enumerate() {
            let label = if used[i] {
                "tp"
            } else if gt.iter().any(|&(s, d, n)| n == m && s < t && t < s + d + 0.5) {
                dup += 1;
                "fp_dup"
            } else if gt.iter().any(|&(s, _, n)| (t - s) > -0.05 && (t - s) < 0.25 && [12i32, 19, 24, 28, 31, -12, -19, -24].contains(&(m as i32 - n as i32))) {
                harm += 1;
                "fp_harm"
            } else if gt.iter().any(|&(s, _, n)| (t - s) > -0.05 && (t - s) < 0.25 && (m as i32 - n as i32).abs() <= 2) {
                neigh += 1;
                "fp_neigh"
            } else {
                other += 1;
                "fp_other"
            };
            if let Some(f) = fmap.get(&(t.to_bits(), m)) {
                rows.push_str(&format!("gs_p{}_{},{label},{t:.4},{m}", pg / 100, pg % 100));
                for v in f {
                    rows.push_str(&format!(",{v:.5}"));
                }
                rows.push('\n');
            }
        }
        let fp = dup + harm + neigh + other;
        let pr = tp as f64 / (tp + fp).max(1) as f64;
        let rc = tp as f64 / gt.len().max(1) as f64;
        println!("program {:3} #{}: notes {:4} TP {tp:4} FP {fp:4} ({dup}/{harm}/{neigh}/{other})  P {pr:.3} R {rc:.3} F1 {:.3}", pg / 100, pg % 100, gt.len(), 2.0 * pr * rc / (pr + rc).max(1e-9));
        atp += tp;
        afp += fp;
        an += gt.len();
    }
    let pr = atp as f64 / (atp + afp).max(1) as f64;
    let rc = atp as f64 / an.max(1) as f64;
    println!("ALL: notes {an} TP {atp} FP {afp}  P {pr:.3} R {rc:.3} F1 {:.3}", 2.0 * pr * rc / (pr + rc).max(1e-9));
    if let Some(out) = dump {
        std::fs::write(out, rows).unwrap();
    }
}

/// Record what Windows plays on an output device (WASAPI loopback), e.g. a video in a
/// browser, without a microphone. Works with the speakers muted.
fn loopback(args: &[String]) {
    let dir = PathBuf::from(args.get(2).expect("dir"));
    std::fs::create_dir_all(&dir).unwrap();
    let out: String = arg(args, "--out").expect("--out");
    let secs: f32 = arg(args, "--secs").unwrap_or(30.0);
    let name: String = arg(args, "--name").unwrap_or("loop".into());
    let dev = find_out(&out);
    let sup = dev.default_output_config().unwrap();
    let cfg: cpal::StreamConfig = sup.config();
    let sr = cfg.sample_rate;
    let ch = cfg.channels as usize;
    let (mut prod, mut cons) = rtrb::RingBuffer::<f32>::new(SR as usize * 30);
    let stream = match sup.sample_format() {
        cpal::SampleFormat::F32 => dev.build_input_stream::<f32, _, _>(
            cfg.clone(),
            move |data: &[f32], _| {
                for fr in data.chunks(ch) {
                    let m = fr.iter().sum::<f32>() / ch as f32;
                    let _ = prod.push(m);
                }
            },
            |e| eprintln!("loopback err {e}"),
            None,
        ),
        f => panic!("format {f:?} not handled"),
    }
    .expect("loopback stream");
    stream.play().unwrap();
    let mut rec = Vec::new();
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f32() < secs {
        while let Ok(x) = cons.pop() {
            rec.push(x);
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    drop(stream);
    let rms = (rec.iter().map(|x| x * x).sum::<f32>() / rec.len().max(1) as f32).sqrt();
    eprintln!("loopback {:.1}s @ {sr} Hz, rms {:.1} dBFS", rec.len() as f32 / sr as f32, 20.0 * rms.max(1e-9).log10());
    wav::write(&dir.join(format!("{name}.wav")), &rec, sr).unwrap();
}

fn load_tpl(args: &[String], msr: u32) -> Templates {
    match arg::<String>(args, "--profile") {
        Some(p) => Templates::load(Path::new(&p)).expect("load profile"),
        None => {
            let samples = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("samples");
            let bank = Arc::new(SampleBank::load_dir(&samples).unwrap());
            Templates::from_renders(msr as f32, 440.0, |n, v| render_note(&bank, n, v, 0.4, msr as f32))
        }
    }
}

fn params(args: &[String]) -> DetectorParams {
    let mut p = DetectorParams::default();
    p.note_lo = 36;
    p.note_hi = 96;
    if let Some(v) = arg(args, "--sens") { p.sensitivity = v; }
    if let Some(v) = arg(args, "--rel") { p.rel_threshold = v; }
    if let Some(v) = arg(args, "--harm") { p.harmonic_reject = v; }
    if let Some(v) = arg(args, "--sparsity") { p.sparsity = v; }
    if let Some(v) = arg(args, "--confirm") { p.confirm_frames = v; }
    if let Some(v) = arg(args, "--lo") { p.note_lo = v; }
    if let Some(v) = arg(args, "--hi") { p.note_hi = v; }
    if let Some(v) = arg(args, "--vf") { p.voice_filter = v; }
    p
}

// ------------------------------------------------------------------ scoring

fn envelope(x: &[f32], sr: u32) -> Vec<f32> {
    // 2 ms frames of high-passed energy, log-compressed
    let w = (sr as usize / 500).max(1);
    let mut prev = 0.0f32;
    let mut out = Vec::with_capacity(x.len() / w + 1);
    for c in x.chunks(w) {
        let mut e = 0.0f32;
        for &v in c {
            let d = v - prev;
            prev = v;
            e += d * d;
        }
        out.push((e / c.len() as f32 + 1e-10).ln());
    }
    // onset-ish: positive difference
    let mut d = vec![0.0f32; out.len()];
    for i in 1..out.len() {
        d[i] = (out[i] - out[i - 1]).max(0.0);
    }
    d
}

/// Lag (in envelope frames) of `rec` relative to `stim` over [a, b), searching lags in
/// [lag0 - span, lag0 + span].
fn best_lag(stim: &[f32], rec: &[f32], a: usize, b: usize, lag0: i64, span: i64) -> (i64, f32) {
    let mut best = (lag0, f32::MIN);
    for lag in lag0 - span..=lag0 + span {
        let mut s = 0.0f32;
        for i in a..b.min(stim.len()) {
            let j = i as i64 + lag;
            if j >= 0 && (j as usize) < rec.len() {
                s += stim[i] * rec[j as usize];
            }
        }
        if s > best.1 {
            best = (lag, s);
        }
    }
    best
}

fn score(args: &[String]) {
    let dir = PathBuf::from(args.get(2).expect("dir"));
    let rec_name: String = arg(args, "--rec").unwrap_or("rec".into());
    let verbose = args.iter().any(|a| a == "-v");
    let stim = read_wav_48k(&dir.join("stim.wav"));
    let (msr, rec) = decode_file(&dir.join(format!("{rec_name}.wav"))).expect("recording");
    let truth: Vec<(f64, f64, u8)> = std::fs::read_to_string(dir.join("truth.csv"))
        .unwrap()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            Some((f.first()?.parse().ok()?, f.get(1)?.parse().ok()?, f.get(2)?.parse().ok()?))
        })
        .collect();
    let segs: Vec<(String, f64, f64)> = std::fs::read_to_string(dir.join("segments.csv"))
        .unwrap()
        .lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split(',').collect();
            Some((f.first()?.to_string(), f.get(1)?.parse().ok()?, f.get(2)?.parse().ok()?))
        })
        .collect();

    // ---- alignment (recording time = stim time + offset), per segment
    let rec48 = resample(&rec, msr, SR);
    let es = envelope(&stim, SR);
    let er = envelope(&rec48, SR);
    let fps = 500.0;
    let (glag, _) = best_lag(&es, &er, (3.0 * fps) as usize, (6.0 * fps) as usize, 0, (1.5 * fps) as i64);
    let mut offsets = Vec::new();
    for (_, a, b) in &segs {
        let (l, _) = best_lag(&es, &er, (*a * fps) as usize, (*b * fps) as usize, glag, (0.05 * fps) as i64);
        offsets.push(l as f64 / fps);
    }
    eprintln!("alignment: start {:+.3}s, per segment {:?}", glag as f64 / fps, offsets.iter().map(|o| format!("{o:+.3}")).collect::<Vec<_>>());

    // ---- detection
    let tpl = load_tpl(args, msr);
    let p = params(args);
    let gain: f32 = arg(args, "--gain").unwrap_or(1.0);
    let rec: Vec<f32> = rec.iter().map(|x| x * gain).collect();
    let mut det = Detector::new(msr as f32, &tpl, p.clone());
    let dump: Option<String> = arg(args, "--feats");
    if dump.is_some() {
        det.feats = Some(Vec::new());
    }
    let mut evs = Vec::new();
    let frames_out: Option<String> = arg(args, "--frames");
    let mut fr = String::from("t,energy,drift,drift_s,glide,glide_s\n");
    for c in rec.chunks(det.hop()) {
        det.process(c, &mut evs);
        if frames_out.is_some() {
            fr.push_str(&format!("{:.4},{:.6},{:.2},{:.2},{:.3},{:.3}\n", det.time(), det.energy, det.drift, det.drift_s, det.glide, det.glide_s));
        }
    }
    if let Some(p) = frames_out {
        std::fs::write(p, fr).unwrap();
    }
    let ons: Vec<(f64, u8)> = evs.iter().filter_map(|e| if let DetEvent::On { note, t, .. } = e { Some((*t, *note)) } else { None }).collect();
    let feats = det.feats.take().unwrap_or_default();
    let fmap: HashMap<(u64, u8), [f32; micro_piano_lib::dsp::detector::N_FEAT]> = feats.iter().map(|(t, n, f)| ((t.to_bits(), *n), *f)).collect();
    let mut rows = String::from("seg,label,t,note");
    for n in micro_piano_lib::dsp::detector::FEAT_NAMES {
        rows.push(',');
        rows.push_str(n);
    }
    rows.push('\n');

    // ---- per segment scoring
    let (mut all_tp, mut all_fp, mut all_n, mut noise_fp, mut noise_secs) = (0usize, 0usize, 0usize, 0usize, 0.0f64);
    let mut lat_all = Vec::new();
    println!("{:18} {:>5} {:>5} {:>5} {:>5}  {:>6} {:>6}  {:>5}  FP kinds (dup/harm/neigh/other)", "segment", "notes", "TP", "FP", "miss", "P", "R", "F1");
    for (si, (name, a, b)) in segs.iter().enumerate() {
        let off = offsets[si];
        let gt: Vec<(f64, f64, u8)> = truth.iter().filter(|x| x.0 >= *a && x.0 < *b && x.2 >= p.note_lo && x.2 <= p.note_hi).map(|x| (x.0 + off, x.1, x.2)).collect();
        let det: Vec<(f64, u8)> = ons.iter().filter(|o| o.0 >= a + off && o.0 < b + off).copied().collect();
        let mut used = vec![false; det.len()];
        let mut tp = 0;
        let mut missed = Vec::new();
        for &(s, _, n) in &gt {
            let hit = det.iter().enumerate().find(|(i, x)| !used[*i] && x.1 == n && x.0 >= s - 0.04 && x.0 <= s + 0.15).map(|(i, _)| i);
            match hit {
                Some(i) => {
                    used[i] = true;
                    tp += 1;
                    lat_all.push(det[i].0 - s);
                }
                None => missed.push((s, n)),
            }
        }
        let fps_: Vec<(f64, u8)> = det.iter().zip(&used).filter(|(_, u)| !**u).map(|(d, _)| *d).collect();
        let (mut dup, mut harm, mut neigh, mut other) = (0, 0, 0, 0);
        for (i, &(t, m)) in det.iter().enumerate() {
            let label = if used[i] {
                "tp"
            } else if gt.is_empty() {
                "fp_bg"
            } else if gt.iter().any(|&(s, d, n)| n == m && s < t && t < s + d + 0.5) {
                "fp_dup"
            } else if gt.iter().any(|&(s, _, n)| (t - s) > -0.05 && (t - s) < 0.25 && [12i32, 19, 24, 28, 31, -12, -19, -24].contains(&(m as i32 - n as i32))) {
                "fp_harm"
            } else if gt.iter().any(|&(s, _, n)| (t - s) > -0.05 && (t - s) < 0.25 && (m as i32 - n as i32).abs() <= 2) {
                "fp_neigh"
            } else {
                "fp_other"
            };
            if let Some(f) = fmap.get(&(t.to_bits(), m)) {
                rows.push_str(&format!("{name},{label},{t:.4},{m}"));
                for v in f {
                    rows.push_str(&format!(",{v:.5}"));
                }
                rows.push('\n');
            }
        }
        for &(t, m) in &fps_ {
            let sounding = gt.iter().any(|&(s, d, n)| n == m && s < t && t < s + d + 0.5);
            let harmonic = gt.iter().any(|&(s, _, n)| (t - s) > -0.05 && (t - s) < 0.25 && [12i32, 19, 24, 28, 31, -12, -19, -24].contains(&(m as i32 - n as i32)));
            let neighbour = gt.iter().any(|&(s, _, n)| (t - s) > -0.05 && (t - s) < 0.25 && (m as i32 - n as i32).abs() <= 2);
            if sounding {
                dup += 1
            } else if harmonic {
                harm += 1
            } else if neighbour {
                neigh += 1
            } else {
                other += 1
            }
        }
        let fp = fps_.len();
        let pr = tp as f64 / (tp + fp).max(1) as f64;
        let rc = tp as f64 / gt.len().max(1) as f64;
        let f1 = if pr + rc > 0.0 { 2.0 * pr * rc / (pr + rc) } else { 0.0 };
        if gt.is_empty() {
            noise_fp += fp;
            noise_secs += b - a;
            println!("{name:18} {:>5} {:>5} {:>5} {:>5}  {:>6} {:>6}  {:>5}  {:.1} false notes/min", 0, "-", fp, "-", "-", "-", "-", fp as f64 / (b - a) * 60.0);
        } else {
            all_tp += tp;
            all_fp += fp;
            all_n += gt.len();
            println!("{name:18} {:>5} {:>5} {:>5} {:>5}  {:>6.3} {:>6.3}  {:>5.3}  {dup}/{harm}/{neigh}/{other}", gt.len(), tp, fp, missed.len(), pr, rc, f1);
        }
        if verbose {
            for (t, m) in fps_.iter().take(30) {
                println!("      FP {:7.3} {}", t - off, note_name(*m));
            }
            for (t, m) in missed.iter().take(15) {
                println!("      MISS {:7.3} {}", t - off, note_name(*m));
            }
        }
    }
    if let Some(path) = dump {
        std::fs::write(&path, rows).unwrap();
        eprintln!("features → {path}");
    }
    let pr = all_tp as f64 / (all_tp + all_fp).max(1) as f64;
    let rc = all_tp as f64 / all_n.max(1) as f64;
    let f1 = 2.0 * pr * rc / (pr + rc).max(1e-9);
    lat_all.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let med = lat_all.get(lat_all.len() / 2).copied().unwrap_or(0.0) * 1000.0;
    println!(
        "MUSIC  notes {all_n} TP {all_tp} FP {all_fp}  P {pr:.3} R {rc:.3} F1 {f1:.3}  latency median {med:.0} ms   |  NOISE/VOICE {noise_fp} false notes in {noise_secs:.0}s ({:.1}/min)",
        noise_fp as f64 / noise_secs.max(1.0) * 60.0
    );
}
