//! Offline accuracy / latency test for the note detector.
//!
//! Renders a MIDI file with the bundled piano (optionally detuned, coloured and noisy to
//! imitate a different instrument + microphone), runs the real-time detector over it and
//! compares detected note-ons against the file.
//!
//! cargo run --release --bin eval -- <file.mid> [--secs 60] [--detune 15] [--noise -50]
//!     [--tone dark|bright] [--sens 0.55] [--rel 0.16] [--sparsity 0.25] [--harm 0.3] [-v]

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use micro_piano_lib::audio::samples::SampleBank;
use micro_piano_lib::audio::synth::{render_note, Synth};
use micro_piano_lib::dsp::{DetEvent, Detector, DetectorParams, Templates};
use micro_piano_lib::midi::file::load_song;
use micro_piano_lib::notes::note_name;

fn arg<T: std::str::FromStr>(args: &[String], key: &str) -> Option<T> {
    args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok())
}

struct Lcg(u64);
impl Lcg {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f32 / (1u64 << 31) as f32) * 2.0 - 1.0
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let Some(path) = args.get(1).filter(|a| !a.starts_with("--")) else {
        eprintln!("usage: eval <file.mid> [options]");
        std::process::exit(2);
    };
    let secs_limit: f64 = arg(&args, "--secs").unwrap_or(90.0);
    let detune: f64 = arg(&args, "--detune").unwrap_or(0.0);
    let noise_db: f32 = arg(&args, "--noise").unwrap_or(-200.0);
    let tone: String = arg(&args, "--tone").unwrap_or_default();
    let verbose = args.iter().any(|a| a == "-v");
    let mut params = DetectorParams::default();
    if let Some(v) = arg(&args, "--sens") { params.sensitivity = v; }
    if let Some(v) = arg(&args, "--rel") { params.rel_threshold = v; }
    if let Some(v) = arg(&args, "--sparsity") { params.sparsity = v; }
    if let Some(v) = arg(&args, "--harm") { params.harmonic_reject = v; }
    if let Some(v) = arg(&args, "--confirm") { params.confirm_frames = v; }
    if let Some(v) = arg(&args, "--restrike") { params.restrike_share = v; }

    let sr = 48000.0f32;
    let samples_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("samples");
    let t0 = Instant::now();
    let bank = Arc::new(SampleBank::load_dir(&samples_dir).expect("load samples"));
    eprintln!("samples: {} zones in {:.2?}", bank.zones.len(), t0.elapsed());
    let t0 = Instant::now();
    let tpl = Templates::from_renders(sr, 440.0, |n, v| render_note(&bank, n, v, 0.3, sr));
    eprintln!("templates in {:.2?}", t0.elapsed());

    if args.iter().any(|a| a == "--debug-onsets") { debug_onsets(&bank); return; }
    if args.iter().any(|a| a == "--debug-self") { debug_self(&bank, &tpl); return; }
    let mut song = if path == "scale" {
        // chromatic single notes C2..C7, then triads
        let mut notes = Vec::new();
        let mut t = 0.5;
        let vel: u8 = arg(&args, "--vel").unwrap_or(70);
        for n in 36u8..=96 {
            notes.push(micro_piano_lib::midi::file::SongNote { n, s: t, d: 0.35, v: vel, tr: 0, ch: 0, hand: 0 });
            t += 0.5;
        }
        for root in (36u8..=84).step_by(5) {
            for iv in [0u8, 4, 7] {
                notes.push(micro_piano_lib::midi::file::SongNote { n: root + iv, s: t, d: 0.5, v: vel, tr: 0, ch: 0, hand: 0 });
            }
            t += 0.8;
        }
        micro_piano_lib::midi::file::Song { name: "scale".into(), path: String::new(), duration: t, bpm: 120.0, beats: vec![], bars: vec![], tracks: vec![], notes, pedal: vec![] }
    } else if path.ends_with(".csv") {
        // reference notes: start,duration,note
        let text = std::fs::read_to_string(path).expect("read csv");
        let mut notes = Vec::new();
        for line in text.lines() {
            let f: Vec<&str> = line.split(',').collect();
            if f.len() == 3 {
                if let (Ok(s), Ok(d), Ok(n)) = (f[0].parse::<f64>(), f[1].parse::<f64>(), f[2].parse::<u8>()) {
                    notes.push(micro_piano_lib::midi::file::SongNote { n, s, d, v: 80, tr: 0, ch: 0, hand: 0 });
                }
            }
        }
        let duration = notes.iter().map(|n| n.s + n.d).fold(0.0, f64::max);
        micro_piano_lib::midi::file::Song { name: "reference".into(), path: path.clone(), duration, bpm: 120.0, beats: vec![], bars: vec![], tracks: vec![], notes, pedal: vec![] }
    } else {
        load_song(Path::new(path)).expect("load midi")
    };
    song.notes.retain(|n| n.n >= 21 && n.n <= 108);
    let secs = (song.duration + 1.0).min(secs_limit);
    eprintln!("song: {} — {} notes, {:.1}s (testing {:.1}s), {:.0} bpm", song.name, song.notes.len(), song.duration, secs, song.bpm);

    // ---- render ----
    let total = (secs * sr as f64) as usize;
    let mut evs: Vec<(usize, bool, u8, u8)> = Vec::new();
    for n in &song.notes {
        if n.s >= secs {
            continue;
        }
        evs.push(((n.s * sr as f64) as usize, true, n.n, n.v));
        evs.push((((n.s + n.d) * sr as f64) as usize, false, n.n, 0));
    }
    evs.sort_by_key(|e| (e.0, e.1));
    // Declaring a different output rate shifts the pitch: imitates a detuned instrument.
    let synth_sr = sr as f64 * 2f64.powf(-detune / 1200.0);
    let mut synth = Synth::new(Some(bank.clone()), synth_sr as f32);
    synth.handle(micro_piano_lib::audio::synth::SynthCmd::Volume(0.7));
    let mut audio = vec![0.0f32; total];
    let block = 64;
    let mut ei = 0;
    let mut pos = 0;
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
    // colouring + noise
    let mut rng = Lcg(12345);
    let namp = 10f32.powf(noise_db / 20.0);
    let mut lp = 0.0f32;
    let mut hp_prev_in = 0.0f32;
    let mut hp = 0.0f32;
    for x in audio.iter_mut() {
        let mut y = *x;
        match tone.as_str() {
            "dark" => { lp += (y - lp) * 0.18; y = lp; }
            "bright" => { hp = 0.92 * (hp + y - hp_prev_in); hp_prev_in = y; y = y * 0.5 + hp * 0.9; }
            _ => {}
        }
        *x = y + rng.next() * namp;
    }
    // Real recording instead of the render (the MIDI is then only a reference).
    let wav: Option<String> = arg(&args, "--wav");
    if let Some(w) = &wav {
        let (wsr, mut data) = micro_piano_lib::audio::samples::decode_file(Path::new(w)).expect("decode wav");
        assert_eq!(wsr, 48000, "convert the recording to 48 kHz first");
        let peak = data.iter().fold(0.0f32, |m, x| m.max(x.abs())).max(1e-6);
        let gain: f32 = arg(&args, "--gain").unwrap_or(0.3 / peak);
        for x in &mut data {
            *x *= gain;
        }
        data.truncate((secs_limit * sr as f64) as usize);
        eprintln!("recording: {:.1}s, peak {:.3} → gain {:.2}", data.len() as f32 / sr, peak, gain);
        audio = data;
    }

    // ---- detect ----
    let mut det = Detector::new(sr, &tpl, params.clone());
    let mut out: Vec<DetEvent> = Vec::new();
    let t0 = Instant::now();
    let trace: Option<(f64, f64)> = match (arg::<f64>(&args, "--trace-from"), arg::<f64>(&args, "--trace-to")) {
        (Some(a), Some(b)) => Some((a, b)),
        _ => None,
    };
    if let Some((a, b)) = trace {
        let hop = det.hop();
        for chunk in audio.chunks(hop) {
            let before = out.len();
            det.process(chunk, &mut out);
            let t = det.time();
            if t < a || t > b {
                continue;
            }
            let acts = det.activations();
            let mut idx: Vec<usize> = (0..acts.len()).collect();
            idx.sort_by(|&x, &y| acts[y].partial_cmp(&acts[x]).unwrap());
            let top: Vec<String> = idx.iter().take(6).map(|&i| format!("{}:{:.4}", note_name(21 + i as u8), acts[i])).collect();
            let evs: Vec<String> = out[before..].iter().map(|e| format!("{e:?}")).collect();
            println!(
                "t={:.4} tau={:?} onset={} flux={:.4} | {} {}",
                t,
                det.attack_frame(),
                det.onset_fired,
                det.flux,
                top.join(" "),
                evs.join(" ")
            );
        }
    } else {
        for chunk in audio.chunks(480) {
            det.process(chunk, &mut out);
        }
    }
    let el = t0.elapsed().as_secs_f64();
    eprintln!("detector: {:.1}x realtime ({:.2}s for {:.1}s)", secs / el, el, secs);

    // ---- score ----
    let ons: Vec<(f64, u8)> = out.iter().filter_map(|e| if let DetEvent::On { note, t, .. } = e { Some((*t, *note)) } else { None }).collect();
    let mut secs = secs;
    if wav.is_some() {
        secs = audio.len() as f64 / sr as f64;
        // find the time offset (and octave shift) that best aligns the reference MIDI
        let mut best = (0usize, 0.0f64, 0i32);
        for shift in [-12i32, 0, 12] {
            let mut off = -10.0;
            while off <= 10.0 {
                let mut hits = 0;
                for n in song.notes.iter() {
                    let s = n.s + off;
                    let m = n.n as i32 + shift;
                    if ons.iter().any(|&(t, d)| d as i32 == m && (t - s) > -0.05 && (t - s) < 0.15) {
                        hits += 1;
                    }
                }
                if hits > best.0 {
                    best = (hits, off, shift);
                }
                off += 0.02;
            }
        }
        eprintln!("alignment: offset {:+.2}s, octave shift {:+}, {} reference notes matched", best.1, best.2, best.0);
        for n in song.notes.iter_mut() {
            n.s += best.1;
            n.n = (n.n as i32 + best.2).clamp(0, 127) as u8;
        }
    }
    let gt: Vec<(f64, u8)> = song.notes.iter().filter(|n| n.s > 0.0 && n.s < secs - 0.3 && (21..=108).contains(&n.n)).map(|n| (n.s, n.n)).collect();
    let mut used = vec![false; ons.len()];
    let mut lat = Vec::new();
    let mut missed = Vec::new();
    for &(s, n) in &gt {
        let mut found = None;
        for (i, &(t, m)) in ons.iter().enumerate() {
            if used[i] || m != n {
                continue;
            }
            if t >= s - 0.03 && t <= s + 0.15 {
                found = Some(i);
                break;
            }
            if t > s + 0.15 {
                break;
            }
        }
        match found {
            Some(i) => { used[i] = true; lat.push(ons[i].0 - s); }
            None => missed.push((s, n)),
        }
    }
    let tp = lat.len();
    let fp: Vec<(f64, u8)> = ons.iter().zip(used.iter()).filter(|(_, u)| !**u).map(|(o, _)| *o).collect();
    let mut octave = 0;
    for &(t, m) in &fp {
        if gt.iter().any(|&(s, n)| (t - s).abs() < 0.15 && (n as i32 - m as i32).abs() % 12 == 0 && n != m) {
            octave += 1;
        }
    }
    // FP categories: re-detection of a note that is still sounding, harmonic ghost, other.
    let (mut dup, mut harm, mut neigh, mut other) = (0, 0, 0, 0);
    for &(t, m) in &fp {
        let sounding = song.notes.iter().any(|n| n.n == m && n.s < t && t < n.s + n.d + 0.6);
        let harmonic = song.notes.iter().any(|n| {
            (t - n.s) > -0.05 && (t - n.s) < 0.2 && [12i32, 19, 24, 28, 31, -12, -19, -24].contains(&(m as i32 - n.n as i32))
        });
        let neighbour = song.notes.iter().any(|n| (t - n.s) > -0.05 && (t - n.s) < 0.2 && (m as i32 - n.n as i32).abs() <= 2 && m != n.n);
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
    eprintln!("FP breakdown: re-detect of sounding note {dup}, harmonic {harm}, neighbour {neigh}, other {other}");
    let p = tp as f64 / (tp + fp.len()).max(1) as f64;
    let r = tp as f64 / gt.len().max(1) as f64;
    let f1 = if p + r > 0.0 { 2.0 * p * r / (p + r) } else { 0.0 };
    lat.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let q = |x: f64| lat.get(((lat.len() as f64 - 1.0) * x) as usize).copied().unwrap_or(0.0) * 1000.0;
    println!(
        "notes={} detected={} TP={} FP={} (octave {}) missed={}  P={:.3} R={:.3} F1={:.3}  latency ms: p10={:.0} median={:.0} p90={:.0}",
        gt.len(), ons.len(), tp, fp.len(), octave, missed.len(), p, r, f1, q(0.1), q(0.5), q(0.9)
    );
    if let (Some(a), Some(b)) = (arg::<f64>(&args, "--from"), arg::<f64>(&args, "--to")) {
        println!("-- timeline {a}..{b}");
        let mut rows: Vec<(f64, String)> = Vec::new();
        for n in song.notes.iter().filter(|n| n.s >= a && n.s <= b) {
            rows.push((n.s, format!("  GT   {:7.3}  {:4} v{:3} d{:.2}", n.s, note_name(n.n), n.v, n.d)));
        }
        for e in &out {
            match e {
                DetEvent::On { note, vel, t } if *t >= a && *t <= b => rows.push((*t, format!("        {:7.3}  ON  {:4} v{:3}", t, note_name(*note), vel))),
                DetEvent::Off { note, t } if *t >= a && *t <= b => rows.push((*t, format!("        {:7.3}  off {:4}", t, note_name(*note)))),
                _ => {}
            }
        }
        rows.sort_by(|x, y| x.0.partial_cmp(&y.0).unwrap());
        for (_, r) in rows {
            println!("{r}");
        }
    }
    if verbose {
        println!("-- missed (first 25):");
        for (s, n) in missed.iter().take(25) {
            println!("  {:7.3}s {}", s, note_name(*n));
        }
        println!("-- false positives (first 25):");
        for (t, n) in fp.iter().take(25) {
            println!("  {:7.3}s {}", t, note_name(*n));
        }
    }
}

#[allow(dead_code)]
fn debug_onsets(bank: &Arc<SampleBank>) {
    use micro_piano_lib::dsp::templates::analyze;
    for n in [36u8, 48, 60, 72, 84] {
        for v in [40u8, 70, 100] {
            let a = analyze(48000.0, 440.0, &render_note(bank, n, v, 0.3, 48000.0), n);
            println!("note {} vel {} onset_frame {} (expected ~{}) level {:.4}", note_name(n), v, a.onset_frame, (48000.0 * 0.05 / 256.0) as usize, a.level);
        }
    }
}

#[allow(dead_code)]
fn debug_self(bank: &Arc<SampleBank>, tpl: &Templates) {
    let sr = 48000.0;
    let n = 36u8;
    let mut audio = vec![0.0f32; (sr * 0.05) as usize];
    audio.extend(render_note(bank, n, 100, 0.3, sr));
    let mut det = Detector::new(sr, tpl, DetectorParams::default());
    println!("has_attack={} attack_len={} alt_len={}", det.debug_has_attack(), tpl.attack.len(), tpl.alt.len());
    let mut out = Vec::new();
    let k = (n - 21) as usize;
    for chunk in audio.chunks(det.hop()) {
        det.process(chunk, &mut out);
        let (s, a, t) = det.debug_components(k);
        let acts = det.activations();
        let mut idx: Vec<usize> = (0..acts.len()).collect();
        idx.sort_by(|&x, &y| acts[y].partial_cmp(&acts[x]).unwrap());
        let top: Vec<String> = idx.iter().take(4).map(|&i| format!("{}:{:.4}", note_name(21 + i as u8), acts[i])).collect();
        if det.time() > 0.045 && det.time() < 0.13 {
            println!("t={:.4} tau={:?} C2 steady={:.4} soft={:.4} att={:.4} | {}", det.time(), det.attack_frame(), s, a, t, top.join(" "));
            if let Some(tau) = det.attack_frame() {
                let live = det.spectrum();
                let at = &tpl.attack[tau * 88 + k];
                let g = &tpl.notes[(80 - 21) as usize];
                let cos = |x: &[f32], y: &[f32]| {
                    let d: f32 = x.iter().zip(y).map(|(a, b)| a * b).sum();
                    let nx: f32 = x.iter().map(|a| a * a).sum::<f32>().sqrt();
                    let ny: f32 = y.iter().map(|a| a * a).sum::<f32>().sqrt();
                    d / (nx * ny + 1e-12)
                };
                let argmax = |x: &[f32]| x.iter().enumerate().max_by(|a, b| a.1.partial_cmp(b.1).unwrap()).map(|m| m.0).unwrap_or(0);
                println!(
                    "   cos(live,C2att)={:.3} cos(live,G#5)={:.3} live_sum={:.5} att_sum={:.3} live_argmax={} att_argmax={}",
                    cos(live, at), cos(live, g), live.iter().sum::<f32>(), at.iter().sum::<f32>(), argmax(live), argmax(at)
                );
            }
        }
    }
}
