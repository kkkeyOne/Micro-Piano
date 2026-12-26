//! Rebuild a calibration preset from the raw recordings saved next to it
//! (`profiles/<id>_rec/noise.wav`, `<midi>.wav`), using the current analysis code.
//! recalib <rec_dir> <out.mqtp> [lo] [hi]
use std::collections::HashMap;
use std::sync::Arc;

use micro_piano_lib::audio::samples::{decode_file, SampleBank};
use micro_piano_lib::audio::synth::render_note;
use micro_piano_lib::calib::{analyze_capture, build_templates, noise_floor_of};
use micro_piano_lib::dsp::Templates;
use micro_piano_lib::notes::note_name;

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let dir = std::path::PathBuf::from(a.get(1).expect("usage: recalib <rec_dir> <out.mqtp> [lo] [hi]"));
    let out = a.get(2).expect("out path");
    let lo: u8 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(21);
    let hi: u8 = a.get(4).and_then(|s| s.parse().ok()).unwrap_or(108);
    let (sr, noise) = decode_file(&dir.join("noise.wav")).expect("noise.wav");
    let sr = sr as f32;
    let a4 = 440.0;
    let floor = noise_floor_of(sr, a4, &noise);
    let mut results = HashMap::new();
    for k in lo..=hi {
        let p = dir.join(format!("{k}.wav"));
        if !p.exists() {
            continue;
        }
        let (_, x) = decode_file(&p).expect("decode");
        match analyze_capture(sr, a4, &x, k, &floor) {
            Some(r) => {
                results.insert(k, r);
            }
            None => eprintln!("{}: no strike found", note_name(k)),
        }
    }
    eprintln!("analysed {} keys", results.len());
    let bank = Arc::new(SampleBank::load_dir(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("samples")).unwrap());
    let base = Templates::from_renders(sr, a4, |n, v| render_note(&bank, n, v, 0.4, sr));
    let lo_r = *results.keys().min().expect("no keys");
    let hi_r = *results.keys().max().unwrap();
    let mut t = build_templates(&base, &results, lo_r, hi_r).unwrap();
    t.device = "rebuilt".into();
    t.save(std::path::Path::new(out)).expect("save");
    eprintln!("saved {out}");
}
