//! Levels of saved calibration recordings: how far each key sits above the background.
//! recinfo <rec_dir>
use micro_piano_lib::audio::samples::decode_file;
use micro_piano_lib::notes::note_name;

fn db(x: f32) -> f32 {
    20.0 * x.max(1e-9).log10()
}

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).expect("rec dir"));
    let (sr, noise) = decode_file(&dir.join("noise.wav")).expect("noise");
    let nrms = (noise.iter().map(|x| x * x).sum::<f32>() / noise.len() as f32).sqrt();
    println!("noise rms {:.1} dBFS ({} s)", db(nrms), noise.len() as f32 / sr as f32);
    let win = (0.05 * sr as f32) as usize;
    let mut worst = Vec::new();
    for k in 21u8..=108 {
        let p = dir.join(format!("{k}.wav"));
        let Ok((_, x)) = decode_file(&p) else { continue };
        let peak = x.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        // loudest 50 ms window
        let mut best = 0.0f32;
        for c in x.chunks(win) {
            let r = (c.iter().map(|v| v * v).sum::<f32>() / c.len() as f32).sqrt();
            best = best.max(r);
        }
        let snr = db(best) - db(nrms);
        worst.push((snr, k));
        println!("{:<4} peak {:6.1}  loudest50ms {:6.1}  over noise {:5.1} dB", note_name(k), db(peak), db(best), snr);
    }
    worst.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let w: Vec<String> = worst.iter().take(6).map(|(s, k)| format!("{} {:.0}", note_name(*k), s)).collect();
    println!("lowest margin: {}", w.join(", "));
}
