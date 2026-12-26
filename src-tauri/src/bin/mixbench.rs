//! Two-hand benchmark from one-hand recordings: a left-hand-only stretch and a right-hand-
//! only stretch of a take are summed sample by sample. What each hand played is known from
//! detecting the solo stretches (one hand alone is recognised almost perfectly), so the
//! mixture can be scored exactly: per-hand recall, extra notes, and how much later a note
//! is reported in the mixture than when its hand played alone.
//!
//! mixbench <take.wav> <profile.mqtp> <lh_from> <rh_from> <secs> [<lh_from> <rh_from> <secs> ...]
//! Detector tuning for the mixture comes from the MQ_* environment variables; the solo
//! (truth) runs always use MQ_LEAK_CAL=-1 MQ_FUND_DEFER=0.
use std::path::Path;

use micro_piano_lib::audio::samples::decode_file;
use micro_piano_lib::dsp::{DetEvent, Detector, DetectorParams, Templates};
use micro_piano_lib::notes::note_name;

fn detect(sr: f32, tpl: &Templates, x: &[f32]) -> Vec<(f64, u8)> {
    let p = DetectorParams { note_lo: 36, note_hi: 96, ..DetectorParams::default() };
    let mut d = Detector::new(sr, tpl, p);
    let mut ev = Vec::new();
    for c in x.chunks(d.hop()) {
        d.process(c, &mut ev);
    }
    ev.iter().filter_map(|e| if let DetEvent::On { note, t, .. } = e { Some((*t, *note)) } else { None }).collect()
}

fn set_env(k: &str, v: Option<String>) {
    // single-threaded test tool
    unsafe {
        match v {
            Some(v) => std::env::set_var(k, v),
            None => std::env::remove_var(k),
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let (sr, audio) = decode_file(Path::new(&a[1])).expect("wav");
    let sr_f = sr as f32;
    let tpl = Templates::load(Path::new(&a[2])).expect("profile");
    let user_leak = std::env::var("MQ_LEAK_CAL").ok();
    let user_defer = std::env::var("MQ_FUND_DEFER").ok();
    let mut tot = [(0usize, 0usize); 2];
    let mut lags: [Vec<f64>; 2] = [Vec::new(), Vec::new()];
    let mut extras: Vec<String> = Vec::new();
    let mut total_mix = 0usize;
    for seg in a[3..].chunks(3) {
        let (lf, rf, secs): (f64, f64, f64) = (seg[0].parse().unwrap(), seg[1].parse().unwrap(), seg[2].parse().unwrap());
        let n = (secs * sr as f64) as usize;
        let cut = |from: f64| -> Vec<f32> {
            let s = (from * sr as f64) as usize;
            audio[s.min(audio.len())..(s + n).min(audio.len())].to_vec()
        };
        let lh = cut(lf);
        let rh = cut(rf);
        let len = lh.len().min(rh.len());
        let mix: Vec<f32> = (0..len).map(|i| lh[i] + rh[i]).collect();
        // truth from the solo stretches (reference tuning)
        set_env("MQ_LEAK_CAL", Some("-1".into()));
        set_env("MQ_FUND_DEFER", Some("0".into()));
        let warm = 0.6; // the detector learns the room for its first ~0.4 s
        let truth: [Vec<(f64, u8)>; 2] = [
            detect(sr_f, &tpl, &lh[..len]).into_iter().filter(|x| x.0 > warm).collect(),
            detect(sr_f, &tpl, &rh[..len]).into_iter().filter(|x| x.0 > warm).collect(),
        ];
        set_env("MQ_LEAK_CAL", user_leak.clone());
        set_env("MQ_FUND_DEFER", user_defer.clone());
        let got = detect(sr_f, &tpl, &mix);
        let got: Vec<(f64, u8)> = got.into_iter().filter(|x| x.0 > warm).collect();
        total_mix += got.len();
        let mut used = vec![false; got.len()];
        for (h, tr) in truth.iter().enumerate() {
            for &(t, n) in tr {
                tot[h].0 += 1;
                let mut best: Option<usize> = None;
                for (k, &(tg, ng)) in got.iter().enumerate() {
                    if used[k] || ng != n || tg < t - 0.06 || tg > t + 0.15 {
                        continue;
                    }
                    if best.is_none_or(|b| (got[b].0 - t).abs() > (tg - t).abs()) {
                        best = Some(k);
                    }
                }
                if let Some(k) = best {
                    used[k] = true;
                    tot[h].1 += 1;
                    lags[h].push((got[k].0 - t) * 1000.0);
                }
            }
        }
        for (k, &(t, n)) in got.iter().enumerate() {
            if !used[k] {
                extras.push(format!("{}@{:.2}", note_name(n), lf + t));
            }
        }
    }
    let pct = |v: &mut Vec<f64>, p: f64| -> f64 {
        if v.is_empty() {
            return f64::NAN;
        }
        v.sort_by(|a, b| a.partial_cmp(b).unwrap());
        v[((v.len() - 1) as f64 * p).round() as usize]
    };
    for (h, name) in [(0usize, "left "), (1, "right")] {
        let (e, f) = tot[h];
        let v = &mut lags[h];
        let late = v.iter().filter(|x| **x > 30.0).count();
        println!(
            "{name} found {f:>4}/{e:<4} ({:5.1}%)  later than solo: p50 {:>4.0} p90 {:>4.0} ms, >30 ms late: {late}",
            100.0 * f as f64 / e.max(1) as f64,
            pct(v, 0.5),
            pct(v, 0.9)
        );
    }
    let mut hist: std::collections::BTreeMap<String, usize> = Default::default();
    for e in &extras {
        *hist.entry(e.split('@').next().unwrap().to_string()).or_default() += 1;
    }
    let mut hv: Vec<_> = hist.into_iter().collect();
    hv.sort_by(|a, b| b.1.cmp(&a.1));
    println!(
        "extra {} of {} detections: {}",
        extras.len(),
        total_mix,
        hv.iter().take(12).map(|(n, c)| format!("{n}×{c}")).collect::<Vec<_>>().join(" ")
    );
    let missing = (tot[0].0 - tot[0].1) + (tot[1].0 - tot[1].1);
    println!("SCORE errors = missed {} + extra {} = {}", missing, extras.len(), missing + extras.len());
}
