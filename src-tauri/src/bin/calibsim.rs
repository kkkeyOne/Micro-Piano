//! Offline check of the calibration flow at a given input level.
//! Renders every key of a range with the bundled piano, scales it to the requested peak
//! level, adds background noise and runs it through the detector + CalibSession exactly
//! like the app does.
//! calibsim [peak_dbfs=-45] [noise_dbfs=-88] [lo=36] [hi=96]
use std::sync::Arc;

use micro_piano_lib::audio::samples::SampleBank;
use micro_piano_lib::audio::synth::render_note;
use micro_piano_lib::calib::{CalibAction, CalibSession, CalibSpec};
use micro_piano_lib::dsp::spectrum::n_log_bins;
use micro_piano_lib::dsp::{Detector, DetectorParams, Templates};
use micro_piano_lib::notes::note_name;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let peak_db: f32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(-45.0);
    let noise_db: f32 = a.get(2).and_then(|s| s.parse().ok()).unwrap_or(-88.0);
    let lo: u8 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(36);
    let hi: u8 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(96);
    let sr = 48000.0f32;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("samples");
    let bank = Arc::new(SampleBank::load_dir(&dir).unwrap());
    let tpl = Templates::from_renders(sr, 440.0, |n, v| render_note(&bank, n, v, 0.4, sr));

    // signal: 2.5 s silence, then each key held 1.2 s with 1.0 s gaps
    let mut audio: Vec<f32> = vec![0.0; (2.5 * sr) as usize];
    for k in lo..=hi {
        let mut x = render_note(&bank, k, 90, 1.2, sr);
        let pk = x.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(1e-9);
        let g = 10f32.powf(peak_db / 20.0) / pk;
        for v in &mut x {
            *v *= g;
        }
        audio.extend_from_slice(&x);
        audio.extend(std::iter::repeat(0.0).take((1.0 * sr) as usize));
    }
    // white-ish noise (LCG) at the requested RMS
    let nr = 10f32.powf(noise_db / 20.0) * 3f32.sqrt();
    let mut seed: u32 = 12345;
    for v in &mut audio {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        *v += ((seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * nr;
    }

    let mut det = Detector::new(sr, &tpl, DetectorParams::default());
    let spec = CalibSpec { name: "sim".into(), lo, hi, step: 1, lang: None };
    let mut s = CalibSession::new(spec, sr, 440.0, tpl.clone(), n_log_bins());
    let hop = det.hop();
    let mut evs = Vec::new();
    let mut last_msg = String::new();
    let mut reviews = 0;
    for c in audio.chunks(hop) {
        evs.clear();
        det.process(c, &mut evs);
        if let Some(u) = s.feed(c, det.onset_fired, det.rms, det.raw_spectrum()) {
            if u.message != last_msg {
                if !u.message.starts_with("Держи") && !u.message.starts_with("Нажми") {
                    println!("  [{}] {}", u.key_name, u.message);
                }
                last_msg = u.message.clone();
            }
            if u.state == "review" {
                reviews += 1;
                s.action(CalibAction::Accept);
            }
        }
    }
    let u = s.update();
    let missing: Vec<String> = (lo..=hi).filter(|k| !u.recorded.contains(k)).map(note_name).collect();
    println!(
        "peak {peak_db} dBFS, noise {noise_db} dBFS: recorded {}/{} keys, reviews {reviews}, state {}, noise_db {:.1}",
        u.recorded.len(),
        hi - lo + 1,
        u.state,
        u.noise_db
    );
    if !missing.is_empty() {
        println!("  missing: {}", missing.join(" "));
    }
    // onset alignment check: where did the analysis put the strike inside each capture?
    let (_, keys) = s.recordings();
    let pre = (micro_piano_lib::calib::PRE_ROLL_SECS * sr) as usize / hop;
    let offs: Vec<i64> = keys
        .iter()
        .filter_map(|(k, _)| s.results.get(k).map(|r| r.onset_frame as i64 - pre as i64))
        .collect();
    if !offs.is_empty() {
        let mn = offs.iter().min().unwrap();
        let mx = offs.iter().max().unwrap();
        println!("  onset frame vs trigger: min {mn} max {mx} (frames of {:.1} ms)", hop as f32 / sr * 1000.0);
    }
}
