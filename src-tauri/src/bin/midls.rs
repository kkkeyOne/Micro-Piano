//! Print the chords of a MIDI file with hands: midls <file.mid> [from] [to]
use micro_piano_lib::midi::file::load_song;
use micro_piano_lib::notes::note_name;
fn main() {
    let a: Vec<String> = std::env::args().collect();
    let s = load_song(std::path::Path::new(&a[1])).unwrap();
    let from: f64 = a.get(2).and_then(|x| x.parse().ok()).unwrap_or(0.0);
    let to: f64 = a.get(3).and_then(|x| x.parse().ok()).unwrap_or(1e9);
    for t in &s.tracks { println!("track {} '{}' notes {} mean {:.1} hand {}", t.index, t.name, t.notes, t.mean_pitch, t.hand); }
    let mut last = -1.0; let mut line = String::new();
    for n in s.notes.iter().filter(|n| n.s >= from && n.s <= to) {
        if n.s - last > 0.04 { if !line.is_empty() { println!("{line}"); } line = format!("{:7.2}", n.s); }
        line.push_str(&format!(" {}{}", if n.hand == 1 { "L:" } else { "R:" }, note_name(n.n)));
        last = n.s;
    }
    println!("{line}");
}
