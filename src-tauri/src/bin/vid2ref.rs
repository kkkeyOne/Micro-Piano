//! Extract reference notes from a Synthesia-style piano video (lit keys), for testing the
//! detector on real recordings.
//!
//! cargo run --release --bin vid2ref -- <video.mp4> <out.csv> [--width 854 --height 480
//!     --fps 30 --a0 7.7 --c8 843.6 --white-y 445 --black-y 405]
//!
//! Output CSV: start_seconds,duration_seconds,midi_note

use std::io::{Read, Write};
use std::process::{Command, Stdio};

fn arg<T: std::str::FromStr>(args: &[String], key: &str) -> Option<T> {
    args.iter().position(|a| a == key).and_then(|i| args.get(i + 1)).and_then(|v| v.parse().ok())
}

fn is_black(n: u8) -> bool {
    matches!(n % 12, 1 | 3 | 6 | 8 | 10)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let video = &args[1];
    let out_path = &args[2];
    let w: usize = arg(&args, "--width").unwrap_or(854);
    let h: usize = arg(&args, "--height").unwrap_or(480);
    let fps: f64 = arg(&args, "--fps").unwrap_or(30.0);
    let x_a0: f32 = arg(&args, "--a0").unwrap_or(7.7);
    let x_c8: f32 = arg(&args, "--c8").unwrap_or(843.6);
    let wy: usize = arg(&args, "--white-y").unwrap_or(445);
    let by: usize = arg(&args, "--black-y").unwrap_or(405);

    // key sample positions
    let ww = (x_c8 - x_a0) / 51.0;
    let mut keys: Vec<(u8, usize, usize)> = Vec::new(); // note, x, y
    let mut white = 0usize;
    for n in 21u8..=108 {
        if is_black(n) {
            let x = x_a0 + (white as f32 - 0.5) * ww;
            keys.push((n, x.round() as usize, by));
        } else {
            let x = x_a0 + white as f32 * ww;
            keys.push((n, x.round() as usize, wy));
            white += 1;
        }
    }

    let mut child = Command::new("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i", video, "-f", "rawvideo", "-pix_fmt", "rgb24", "-"])
        .stdout(Stdio::piped())
        .spawn()
        .expect("run ffmpeg");
    let mut stdout = child.stdout.take().unwrap();
    let frame_bytes = w * h * 3;
    let mut buf = vec![0u8; frame_bytes];
    let mut pressed_since: Vec<Option<usize>> = vec![None; keys.len()];
    let mut notes: Vec<(f64, f64, u8, u8)> = Vec::new();
    let mut hand_of: Vec<u8> = vec![0; keys.len()];
    let mut fi = 0usize;
    loop {
        if stdout.read_exact(&mut buf).is_err() {
            break;
        }
        for (k, &(n, x, y)) in keys.iter().enumerate() {
            // average a small patch
            let mut sat = 0.0f32;
            let mut cnt = 0.0f32;
            let mut warm = 0.0f32;
            for dy in 0..3usize {
                for dx in 0..3usize {
                    let xx = (x + dx).saturating_sub(1).min(w - 1);
                    let yy = (y + dy).saturating_sub(1).min(h - 1);
                    let p = (yy * w + xx) * 3;
                    let (r, g, b) = (buf[p] as f32, buf[p + 1] as f32, buf[p + 2] as f32);
                    sat += r.max(g).max(b) - r.min(g).min(b);
                    warm += r - b;
                    cnt += 1.0;
                }
            }
            let on = sat / cnt > 70.0;
            match (on, pressed_since[k]) {
                (true, None) => {
                    pressed_since[k] = Some(fi);
                    hand_of[k] = if warm > 0.0 { 0 } else { 1 };
                }
                (false, Some(s)) => {
                    notes.push((s as f64 / fps, (fi - s) as f64 / fps, n, hand_of[k]));
                    pressed_since[k] = None;
                }
                _ => {}
            }
        }
        fi += 1;
    }
    for (k, s) in pressed_since.iter().enumerate() {
        if let Some(s) = s {
            notes.push((*s as f64 / fps, (fi - s) as f64 / fps, keys[k].0, hand_of[k]));
        }
    }
    let _ = child.wait();
    notes.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap().then(a.2.cmp(&b.2)));
    if out_path.to_lowercase().ends_with(".mid") {
        write_midi(out_path, &notes, &args);
    } else {
        let mut f = std::fs::File::create(out_path).expect("create output");
        for (s, d, n, _) in &notes {
            writeln!(f, "{:.4},{:.4},{}", s, d, n).unwrap();
        }
    }
    eprintln!("{} frames, {} notes → {}", fi, notes.len(), out_path);
}

/// Two-track MIDI (right hand = orange keys, left hand = blue keys), 120 bpm grid.
fn write_midi(path: &str, notes: &[(f64, f64, u8, u8)], args: &[String]) {
    use midly::num::{u15, u24, u28, u4, u7};
    use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
    let tpq: u16 = 480;
    let ticks_per_sec = tpq as f64 * 2.0; // 120 bpm
    let lead: f64 = arg(args, "--trim").unwrap_or(-1.0);
    // shift so the first note starts after a 1 s count-in
    let first = notes.iter().map(|n| n.0).fold(f64::INFINITY, f64::min);
    let shift = if lead >= 0.0 { lead - first } else { 1.0 - first };
    let names: [&[u8]; 2] = [b"Right hand", b"Left hand"];
    let mut smf = Smf::new(Header::new(Format::Parallel, Timing::Metrical(u15::new(tpq))));
    let mut tempo = vec![
        TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(500_000))) },
        TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(MetaMessage::TimeSignature(4, 2, 24, 8)) },
    ];
    tempo.push(TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(MetaMessage::EndOfTrack) });
    smf.tracks.push(tempo);
    for hand in 0..2u8 {
        let mut evs: Vec<(u64, bool, u8)> = Vec::new();
        for &(s, d, n, _) in notes.iter().filter(|x| x.3 == hand) {
            let on = ((s + shift).max(0.0) * ticks_per_sec).round() as u64;
            let off = ((s + shift + d).max(0.0) * ticks_per_sec).round() as u64;
            evs.push((on, true, n));
            evs.push((off.max(on + 1), false, n));
        }
        evs.sort_by_key(|e| (e.0, e.1)); // offs before ons at the same tick
        let mut track = vec![TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(MetaMessage::TrackName(names[hand as usize])) }];
        let mut last = 0u64;
        for (t, on, n) in evs {
            let msg = if on { MidiMessage::NoteOn { key: u7::new(n), vel: u7::new(80) } } else { MidiMessage::NoteOff { key: u7::new(n), vel: u7::new(0) } };
            track.push(TrackEvent { delta: u28::new((t - last) as u32), kind: TrackEventKind::Midi { channel: u4::new(hand), message: msg } });
            last = t;
        }
        track.push(TrackEvent { delta: u28::new(0), kind: TrackEventKind::Meta(MetaMessage::EndOfTrack) });
        smf.tracks.push(track);
    }
    smf.save(path).expect("write midi");
    let rh = notes.iter().filter(|n| n.3 == 0).count();
    eprintln!("MIDI: {} right-hand + {} left-hand notes → {}", rh, notes.len() - rh, path);
}
