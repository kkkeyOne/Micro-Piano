//! Compare a recorded performance (line-in / mic WAV) with the MIDI of the piece.
//!
//! A human never plays exactly in the file's tempo, so the take is aligned to the score
//! first: reference chords and detected chords are matched with a local alignment
//! (Smith-Waterman on note sets), the matched pairs give a piecewise-linear time map,
//! and then every reference note is looked up near its mapped time.
//!
//! Reports per hand: recall, extra notes, and latency (detection time minus the acoustic
//! onset the detector saw), split by "both hands strike together" vs "one hand alone".
//!
//! takecmp <take.wav> <reference.mid> [--profile p.mqtp] [--from s] [--to s]
//!         [--rel x] [--sens x] [--harm x] [--confirm n] [--list n] [--shift st]
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use micro_piano_lib::audio::samples::{decode_file, SampleBank};
use micro_piano_lib::audio::synth::render_note;
use micro_piano_lib::dsp::{DetEvent, Detector, DetectorParams, Templates};
use micro_piano_lib::midi::file::load_song;
use micro_piano_lib::notes::note_name;

fn opt<T: std::str::FromStr>(a: &[String], k: &str) -> Option<T> {
    a.iter().position(|x| x == k).and_then(|i| a.get(i + 1)).and_then(|v| v.parse().ok())
}

#[derive(Clone)]
struct Group {
    t: f64,
    notes: Vec<(u8, u8)>, // (note, hand) for reference; hand unused for detections
}

fn group(mut ev: Vec<(f64, u8, u8)>, win: f64) -> Vec<Group> {
    ev.sort_by(|a, b| a.0.partial_cmp(&b.0).unwrap());
    let mut out: Vec<Group> = Vec::new();
    let mut last = f64::NEG_INFINITY;
    for (t, n, h) in ev {
        if t - last > win || out.is_empty() {
            out.push(Group { t, notes: vec![(n, h)] });
        } else {
            out.last_mut().unwrap().notes.push((n, h));
        }
        last = t;
    }
    out
}

fn sim(a: &Group, b: &Group, shift: i32) -> f64 {
    let sa: BTreeSet<i32> = a.notes.iter().map(|x| x.0 as i32 + shift).collect();
    let sb: BTreeSet<i32> = b.notes.iter().map(|x| x.0 as i32).collect();
    let inter = sa.intersection(&sb).count() as f64;
    let uni = sa.union(&sb).count() as f64;
    if uni == 0.0 { 0.0 } else { inter / uni }
}

/// Smith-Waterman local alignment; returns matched (ref_idx, det_idx) pairs.
fn align(r: &[Group], d: &[Group], shift: i32) -> (f64, Vec<(usize, usize)>) {
    let (n, m) = (r.len(), d.len());
    let gap = -0.45;
    let mut h = vec![0.0f64; (n + 1) * (m + 1)];
    let mut bt = vec![0u8; (n + 1) * (m + 1)];
    let idx = |i: usize, j: usize| i * (m + 1) + j;
    let mut best = (0.0, 0, 0);
    for i in 1..=n {
        for j in 1..=m {
            let s = sim(&r[i - 1], &d[j - 1], shift);
            let diag = h[idx(i - 1, j - 1)] + 2.0 * s - 0.6;
            let up = h[idx(i - 1, j)] + gap;
            let left = h[idx(i, j - 1)] + gap;
            let (v, b) = [(0.0, 0u8), (diag, 1), (up, 2), (left, 3)].into_iter().fold((f64::MIN, 0), |acc, x| if x.0 > acc.0 { x } else { acc });
            h[idx(i, j)] = v;
            bt[idx(i, j)] = b;
            if v > best.0 {
                best = (v, i, j);
            }
        }
    }
    let (mut i, mut j) = (best.1, best.2);
    let mut pairs = Vec::new();
    while i > 0 && j > 0 && h[idx(i, j)] > 0.0 {
        match bt[idx(i, j)] {
            1 => {
                if sim(&r[i - 1], &d[j - 1], shift) >= 0.34 {
                    pairs.push((i - 1, j - 1));
                }
                i -= 1;
                j -= 1;
            }
            2 => i -= 1,
            3 => j -= 1,
            _ => break,
        }
    }
    pairs.reverse();
    (best.0, pairs)
}

fn pct(v: &mut Vec<f64>, p: f64) -> f64 {
    if v.is_empty() {
        return f64::NAN;
    }
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[((v.len() - 1) as f64 * p).round() as usize]
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let wav = a.get(1).expect("usage: takecmp <take.wav> <ref.mid> [--profile p.mqtp]");
    let mid = a.get(2).expect("reference midi");
    let (sr, mut audio) = decode_file(Path::new(wav)).expect("decode");
    let sr = sr as f32;
    let from: f64 = opt(&a, "--from").unwrap_or(0.0);
    let to: f64 = opt(&a, "--to").unwrap_or(1e9);
    let tpl = match opt::<String>(&a, "--profile") {
        Some(p) => Templates::load(Path::new(&p)).expect("profile"),
        None => {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("resources").join("samples");
            let bank = Arc::new(SampleBank::load_dir(&dir).unwrap());
            Templates::from_renders(sr, 440.0, |n, v| render_note(&bank, n, v, 0.4, sr))
        }
    };
    let mut p = DetectorParams { note_lo: 36, note_hi: 96, ..DetectorParams::default() };
    if let Some(v) = opt(&a, "--rel") { p.rel_threshold = v; }
    if let Some(v) = opt(&a, "--sens") { p.sensitivity = v; }
    if let Some(v) = opt(&a, "--harm") { p.harmonic_reject = v; }
    if let Some(v) = opt(&a, "--confirm") { p.confirm_frames = v; }
    if let Some(v) = opt(&a, "--sparsity") { p.sparsity = v; }
    let list: usize = opt(&a, "--list").unwrap_or(40);
    let cut = ((to * sr as f64) as usize).min(audio.len());
    audio.truncate(cut);

    // ---- detect (hop by hop, like the app, to see onset flags)
    let mut det = Detector::new(sr, &tpl, p.clone());
    let hop = det.hop();
    let mut evs = Vec::new();
    let mut onsets: Vec<f64> = Vec::new();
    let mut ons: Vec<(f64, u8)> = Vec::new();
    for c in audio.chunks(hop) {
        evs.clear();
        det.process(c, &mut evs);
        if det.onset_fired {
            // the onset is placed at the start of the hop that showed it
            onsets.push(det.time() - hop as f64 / sr as f64);
        }
        for e in &evs {
            if let DetEvent::On { note, t, .. } = e {
                if *t >= from {
                    ons.push((*t, *note));
                }
            }
        }
    }
    eprintln!("take: {:.1}s, {} note-ons, {} onsets", audio.len() as f32 / sr, ons.len(), onsets.len());

    // ---- reference
    let song = load_song(Path::new(mid)).expect("midi");
    let rnotes: Vec<(f64, u8, u8)> = song.notes.iter().map(|n| (n.s, n.n, n.hand)).collect();
    let rg = group(rnotes, 0.04);
    let dg = group(ons.iter().map(|&(t, n)| (t, n, 0)).collect(), 0.09);

    // ---- align (try octave shifts)
    let shifts: Vec<i32> = match opt::<i32>(&a, "--shift") { Some(s) => vec![s], None => vec![-12, 0, 12] };
    let (mut best_score, mut pairs, mut shift) = (f64::MIN, Vec::new(), 0);
    for s in shifts {
        let (sc, pr) = align(&rg, &dg, s);
        if sc > best_score {
            best_score = sc;
            pairs = pr;
            shift = s;
        }
    }
    if pairs.len() < 4 {
        eprintln!("could not align the take to the reference");
        return;
    }
    let (r0, r1) = (pairs[0].0, pairs.last().unwrap().0);
    eprintln!(
        "aligned: shift {:+}, reference {:.1}–{:.1}s ↔ take {:.1}–{:.1}s, {} anchor chords",
        shift,
        rg[r0].t,
        rg[r1].t,
        dg[pairs[0].1].t,
        dg[pairs.last().unwrap().1].t,
        pairs.len()
    );
    // time map from anchors: reference time -> take time (piecewise linear, monotone)
    let anchors: Vec<(f64, f64)> = pairs.iter().map(|&(i, j)| (rg[i].t, dg[j].t)).collect();
    let map = |t: f64| -> f64 {
        let k = anchors.partition_point(|x| x.0 <= t);
        if k == 0 {
            anchors[0].1 + (t - anchors[0].0)
        } else if k >= anchors.len() {
            let l = anchors[anchors.len() - 1];
            l.1 + (t - l.0)
        } else {
            let (x0, y0) = anchors[k - 1];
            let (x1, y1) = anchors[k];
            if x1 - x0 < 1e-6 { y0 } else { y0 + (t - x0) / (x1 - x0) * (y1 - y0) }
        }
    };

    // ---- evaluate every reference chord inside the aligned span
    let mut used = vec![false; ons.len()];
    let mut lat = [[Vec::new(), Vec::new()], [Vec::new(), Vec::new()]]; // [hand][both?]
    let mut cnt = [[(0usize, 0usize); 2]; 2]; // (expected, found)
    let mut rh_lag = Vec::new(); // right-hand detection minus left-hand detection in the same chord
    let mut lines = Vec::new();
    for gi in r0..=r1 {
        let g = &rg[gi];
        let tm = map(g.t);
        let hands: BTreeSet<u8> = g.notes.iter().map(|x| x.1).collect();
        let both = hands.len() == 2;
        let mut found: Vec<(u8, u8, Option<f64>)> = Vec::new();
        for &(n, h) in &g.notes {
            let target = n as i32 + shift;
            let mut bestk = None;
            let mut bestd = f64::MAX;
            for (k, &(t, m)) in ons.iter().enumerate() {
                if used[k] || m as i32 != target {
                    continue;
                }
                let d = t - tm;
                if d > -0.18 && d < 0.30 && d.abs() < bestd {
                    bestd = d.abs();
                    bestk = Some(k);
                }
            }
            if let Some(k) = bestk {
                used[k] = true;
            }
            found.push((target as u8, h, bestk.map(|k| ons[k].0)));
        }
        // acoustic onset: latest detector onset before the first detection of this chord
        let first = found.iter().filter_map(|f| f.2).fold(f64::MAX, f64::min);
        let ac = if first < f64::MAX { onsets.iter().cloned().filter(|&o| o <= first + 0.001 && o > first - 0.2).fold(f64::NAN, f64::max) } else { f64::NAN };
        let mut lh_first = f64::MAX;
        let mut rh_first = f64::MAX;
        for &(_, h, t) in &found {
            let c = &mut cnt[h as usize][both as usize];
            c.0 += 1;
            if let Some(t) = t {
                c.1 += 1;
                if ac.is_finite() {
                    lat[h as usize][both as usize].push((t - ac) * 1000.0);
                }
                if h == 0 { rh_first = rh_first.min(t) } else { lh_first = lh_first.min(t) }
            }
        }
        if both && lh_first < f64::MAX && rh_first < f64::MAX {
            rh_lag.push((rh_first - lh_first) * 1000.0);
        }
        let bad = found.iter().any(|f| f.2.is_none()) || found.iter().any(|f| f.2.is_some_and(|t| ac.is_finite() && t - ac > 0.09));
        if bad && lines.len() < list {
            let fmt = |h: u8| -> String {
                found
                    .iter()
                    .filter(|f| f.1 == h)
                    .map(|f| match f.2 {
                        Some(t) if ac.is_finite() => format!("{}+{:.0}", note_name(f.0), (t - ac) * 1000.0),
                        Some(_) => note_name(f.0),
                        None => format!("{}✗", note_name(f.0)),
                    })
                    .collect::<Vec<_>>()
                    .join(" ")
            };
            // extra detections near this chord
            let extra: Vec<String> = ons
                .iter()
                .enumerate()
                .filter(|(k, (t, _))| !used[*k] && (*t - tm).abs() < 0.12)
                .map(|(_, (t, n))| format!("{}@{:+.0}", note_name(*n), (t - tm) * 1000.0))
                .collect();
            lines.push(format!("{:7.2}s  LH[{}]  RH[{}]  extra[{}]", tm, fmt(1), fmt(0), extra.join(" ")));
        }
    }
    let span = (dg[pairs[0].1].t - 0.3, dg[pairs.last().unwrap().1].t + 0.5);
    let extras: Vec<(f64, u8)> = ons.iter().enumerate().filter(|(k, (t, _))| !used[*k] && *t > span.0 && *t < span.1).map(|(_, x)| *x).collect();

    println!("\n=== per hand (latency = detection minus the onset the detector heard, ms)");
    for (h, name) in [(0usize, "right"), (1, "left")] {
        for (b, cond) in [(0usize, "alone"), (1, "with other hand")] {
            let (e, f) = cnt[h][b];
            if e == 0 {
                continue;
            }
            let v = &mut lat[h][b];
            println!(
                "{name:<5} {cond:<16} found {f:>4}/{e:<4} ({:>3.0}%)  latency p50 {:>4.0}  p90 {:>4.0}",
                100.0 * f as f64 / e as f64,
                pct(v, 0.5),
                pct(v, 0.9)
            );
        }
    }
    let mut lag = rh_lag.clone();
    println!(
        "right hand after left hand in the same chord: p50 {:.0} ms, p90 {:.0} ms ({} chords)",
        pct(&mut lag, 0.5),
        pct(&mut lag, 0.9),
        rh_lag.len()
    );
    println!("extra notes in the aligned span: {}", extras.len());
    let mut hist: std::collections::BTreeMap<String, usize> = Default::default();
    for &(_, n) in &extras {
        *hist.entry(note_name(n)).or_default() += 1;
    }
    let mut hv: Vec<_> = hist.into_iter().collect();
    hv.sort_by(|a, b| b.1.cmp(&a.1));
    println!("  most frequent: {}", hv.iter().take(10).map(|(n, c)| format!("{n}×{c}")).collect::<Vec<_>>().join(" "));
    println!("\n=== chords with a miss or a late note (>90 ms); note+ms = latency, ✗ = missed");
    for l in &lines {
        println!("{l}");
    }
}
