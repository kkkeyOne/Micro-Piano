//! Dump the strongest components of one key's fingerprint from a preset.
//! profdump <file.mqtp> <midi> [steady|alt|attackN]
use micro_piano_lib::dsp::spectrum::bin_midi;
use micro_piano_lib::dsp::Templates;
use micro_piano_lib::notes::{note_name, NOTE_MIN, NUM_KEYS};
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let t = Templates::load(std::path::Path::new(&a[1])).unwrap();
    let k: u8 = a[2].parse().unwrap();
    let which = a.get(3).map(|s| s.as_str()).unwrap_or("steady");
    let i = (k - NOTE_MIN) as usize;
    let v = match which {
        "alt" => &t.alt[i],
        w if w.starts_with("attack") => { let tau: usize = w[6..].parse().unwrap(); &t.attack[tau * NUM_KEYS + i] }
        _ => &t.notes[i],
    };
    let mut idx: Vec<usize> = (0..v.len()).collect();
    idx.sort_by(|x, y| v[*y].partial_cmp(&v[*x]).unwrap());
    println!("{} {}: top components (midi offset from key, Hz, share)", note_name(k), which);
    for &j in idx.iter().take(24) {
        let m = bin_midi(j);
        let hz = 440.0 * 2f32.powf((m - 69.0) / 12.0);
        println!("  {:+6.2}  {:7.1} Hz  {:.3}", m - k as f32, hz, v[j]);
    }
}
