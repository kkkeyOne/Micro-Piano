//! Inspect a calibration preset (.mqtp): which keys were recorded and what their
//! fingerprints look like (where the energy sits relative to the fundamental).
//! cargo run --release --bin profinfo -- <file.mqtp> [lo] [hi]
use micro_piano_lib::dsp::spectrum::{bin_midi, midi_bin};
use micro_piano_lib::dsp::Templates;
use micro_piano_lib::notes::{note_name, NOTE_MIN};

fn band(t: &[f32], m: f32) -> f32 {
    let c = midi_bin(m);
    let lo = c.saturating_sub(1);
    let hi = (c + 1).min(t.len() - 1);
    t[lo..=hi].iter().sum()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).expect("usage: profinfo <file.mqtp> [lo] [hi]");
    let lo: u8 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(36);
    let hi: u8 = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(96);
    let t = Templates::load(std::path::Path::new(path)).expect("load");
    println!("device: {} a4 {} bins {} alt {} attack {}", t.device, t.a4, t.n_bins, t.alt.len(), t.attack.len());
    println!("key   cal  level      peak@   f0     oct    12th   2oct   >2oct  below");
    for k in lo..=hi {
        let i = (k - NOTE_MIN) as usize;
        let s = &t.notes[i];
        let (pk, _) = s.iter().enumerate().fold((0, 0.0f32), |b, (j, &v)| if v > b.1 { (j, v) } else { b });
        let m = k as f32;
        let f0 = band(s, m);
        let oct = band(s, m + 12.0);
        let tw = band(s, m + 19.02);
        let o2 = band(s, m + 24.0);
        let above: f32 = s.iter().enumerate().filter(|(j, _)| bin_midi(*j) > m + 25.0).map(|(_, v)| v).sum();
        let below: f32 = s.iter().enumerate().filter(|(j, _)| bin_midi(*j) < m - 1.5).map(|(_, v)| v).sum();
        println!(
            "{:<5} {}   {:<9.3e}  {:<6}  {:.2}   {:.2}   {:.2}   {:.2}   {:.2}   {:.2}",
            note_name(k),
            if t.calibrated[i] { "Y" } else { "-" },
            t.level[i],
            format!("{:+.0}", bin_midi(pk) - m),
            f0,
            oct,
            tw,
            o2,
            above,
            below
        );
    }
}
