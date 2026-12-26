//! Record a few seconds from the default microphone, save a WAV and print what the detector hears.
//! cargo run --release --bin miclog -- [seconds] [out.wav]
use std::sync::Arc;
use std::time::{Duration, Instant};

use micro_piano_lib::audio::input;
use micro_piano_lib::audio::samples::SampleBank;
use micro_piano_lib::audio::synth::render_note;
use micro_piano_lib::dsp::{DetEvent, Detector, DetectorParams, Templates};
use micro_piano_lib::notes::note_name;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    if let Some(f) = args.get(1).filter(|a| a.to_lowercase().ends_with(".wav")) {
        analyze_file(f);
        return;
    }
    let secs: f32 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(6.0);
    let out = args.get(2).cloned().filter(|s| s != "-");
    let dev = args.get(3).cloned();
    let (prod, mut cons) = rtrb::RingBuffer::<f32>::new(48000 * 30);
    let mic = input::open_input(dev.as_deref(), prod, input::ChannelMode::Auto, None).or_else(|_| {
        let (p2, c2) = rtrb::RingBuffer::<f32>::new(48000 * 30);
        cons = c2;
        input::open_input_default_buffer(dev.as_deref(), p2, input::ChannelMode::Auto, None)
    }).expect("open mic");
    eprintln!("mic: {} @ {} Hz, recording {secs}s…", mic.name, mic.sr);
    let mic_sr = mic.sr;
    let t0 = Instant::now();
    let mut audio = Vec::new();
    while t0.elapsed().as_secs_f32() < secs {
        while let Ok(x) = cons.pop() { audio.push(x); }
        std::thread::sleep(Duration::from_millis(10));
    }
    drop(mic);
    let sr = mic_sr as f32;
    let rms = (audio.iter().map(|x| x * x).sum::<f32>() / audio.len().max(1) as f32).sqrt();
    let peak = audio.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    eprintln!("{} samples, rms {:.1} dBFS, peak {:.3}", audio.len(), 20.0 * rms.max(1e-9).log10(), peak);
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("samples");
    let bank = Arc::new(SampleBank::load_dir(&dir).unwrap());
    let tpl = Templates::from_renders(sr, 440.0, |n, v| render_note(&bank, n, v, 0.4, sr));
    let mut det = Detector::new(sr, &tpl, DetectorParams::default());
    let mut evs = Vec::new();
    for c in audio.chunks(480) { det.process(c, &mut evs); }
    for e in &evs {
        match e {
            DetEvent::On { note, vel, t } => println!("{t:7.3} ON  {} v{vel}", note_name(*note)),
            DetEvent::Off { note, t } => println!("{t:7.3} off {}", note_name(*note)),
        }
    }
    eprintln!("{} events", evs.len());
    // loudest spectral regions of the recording (what kind of noise is it?)
    if let Some(path) = out {
        let spec = hound_like_wav(&audio, mic_sr);
        std::fs::write(&path, spec).unwrap();
        eprintln!("saved {path}");
    }
}

fn hound_like_wav(x: &[f32], sr: u32) -> Vec<u8> {
    let mut b = Vec::with_capacity(44 + x.len() * 2);
    let data_len = (x.len() * 2) as u32;
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + data_len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&sr.to_le_bytes());
    b.extend_from_slice(&(sr * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&data_len.to_le_bytes());
    for s in x { b.extend_from_slice(&((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()); }
    b
}

fn analyze_file(path: &str) {
    let (sr, audio) = micro_piano_lib::audio::samples::decode_file(std::path::Path::new(path)).expect("decode");
    let sr = sr as f32;
    let args: Vec<String> = std::env::args().collect();
    let opt = |name: &str| args.iter().position(|a| a == name).and_then(|i| args.get(i + 1)).cloned();
    let tpl = match opt("--profile") {
        Some(p) => Templates::load(std::path::Path::new(&p)).expect("load profile"),
        None => {
            let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("samples");
            let bank = Arc::new(SampleBank::load_dir(&dir).unwrap());
            Templates::from_renders(sr, 440.0, |n, v| render_note(&bank, n, v, 0.4, sr))
        }
    };
    let mut params = DetectorParams::default();
    if let Some(v) = opt("--sens") { params.sensitivity = v.parse().unwrap(); }
    if let Some(v) = opt("--rel") { params.rel_threshold = v.parse().unwrap(); }
    if let Some(v) = opt("--harm") { params.harmonic_reject = v.parse().unwrap(); }
    if let Some(v) = opt("--lo") { params.note_lo = v.parse().unwrap(); }
    if let Some(v) = opt("--hi") { params.note_hi = v.parse().unwrap(); }
    let rms = (audio.iter().map(|x| x * x).sum::<f32>() / audio.len().max(1) as f32).sqrt();
    let peak = audio.iter().fold(0.0f32, |m, x| m.max(x.abs()));
    eprintln!("{:.1}s, rms {:.1} dBFS, peak {:.1} dBFS", audio.len() as f32 / sr, 20.0 * rms.max(1e-9).log10(), 20.0 * peak.max(1e-9).log10());
    let mut det = Detector::new(sr, &tpl, params);
    let mut evs = Vec::new();
    for c in audio.chunks(441) {
        det.process(c, &mut evs);
    }
    let mut line = String::new();
    let mut last_t = -1.0;
    for e in &evs {
        if let DetEvent::On { note, t, .. } = e {
            if *t - last_t > 0.08 && !line.is_empty() {
                println!("{line}");
                line.clear();
            }
            if line.is_empty() {
                line = format!("{t:6.2}s ");
            }
            line.push_str(&format!(" {}", note_name(*note)));
            last_t = *t;
        }
    }
    if !line.is_empty() {
        println!("{line}");
    }
    eprintln!("{} note-ons", evs.iter().filter(|e| matches!(e, DetEvent::On { .. })).count());
}
