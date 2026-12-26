//! Level of chosen notes' fundamentals over time in a recording, plus why the detector
//! did not start them. specprobe <wav> <profile.mqtp> <from> <to> <midi,midi,...> [step_ms]
use std::path::Path;
use micro_piano_lib::audio::samples::decode_file;
use micro_piano_lib::dsp::detector::why_names;
use micro_piano_lib::dsp::spectrum::midi_bin;
use micro_piano_lib::dsp::{DetEvent, Detector, DetectorParams, Templates};
use micro_piano_lib::notes::{note_name, NOTE_MIN};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (sr, audio) = decode_file(Path::new(&a[1])).unwrap();
    let tpl = Templates::load(Path::new(&a[2])).unwrap();
    let from: f64 = a[3].parse().unwrap();
    let to: f64 = a[4].parse().unwrap();
    let notes: Vec<u8> = a[5].split(',').map(|x| x.parse().unwrap()).collect();
    let step: f64 = a.get(6).and_then(|x| x.parse().ok()).unwrap_or(20.0) / 1000.0;
    let p = DetectorParams { note_lo: 36, note_hi: 96, ..DetectorParams::default() };
    let mut det = Detector::new(sr as f32, &tpl, p);
    let hop = det.hop();
    let mut evs = Vec::new();
    let mut next = from;
    print!("   t    ");
    for n in &notes { print!("{:>16}", note_name(*n)); }
    println!();
    for c in audio.chunks(hop) {
        evs.clear();
        det.process(c, &mut evs);
        let t = det.time();
        if t < from { continue; }
        if t > to { break; }
        let ons: Vec<String> = evs.iter().filter_map(|e| if let DetEvent::On { note, .. } = e { Some(note_name(*note)) } else { None }).collect();
        if t >= next || !ons.is_empty() {
            next = t + step;
            let s = det.raw_spectrum();
            let acts = det.activations();
            let why = det.why();
            print!("{t:7.3}{} fl{:6.4} r{:4.2} ", if det.onset_fired { "*" } else { " " }, det.flux, det.flux / (det.energy + 1e-9));
            for &n in &notes {
                let k = midi_bin(n as f32);
                let m = s[k.saturating_sub(1)..=(k + 1).min(s.len() - 1)].iter().cloned().fold(0.0f32, f32::max);
                let j = (n - NOTE_MIN) as usize;
                let w = why_names(why[j]);
                let w = if w.len() > 7 { &w[..7] } else { &w[..] };
                print!(" {:>4.0}dB {:>5.3} {:<7}", 20.0 * m.max(1e-9).log10(), acts[j], w);
            }
            if !ons.is_empty() { print!("  ON {}", ons.join(" ")); }
            println!();
        }
    }
}
