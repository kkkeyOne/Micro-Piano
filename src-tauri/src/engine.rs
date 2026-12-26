//! Wires everything together: microphone → detector → router → (keys | MIDI | synth | UI).

use crossbeam_channel::{Receiver, Sender};
use parking_lot::{Mutex, RwLock};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

use crate::audio::input::{self, MicStream};
use crate::audio::monitor::Monitor;
use crate::audio::output::{self, AudioOut, OutMsg};
use crate::audio::samples::SampleBank;
use crate::audio::synth::{render_note, SynthCmd};
use crate::calib::{CalibAction, CalibSession, CalibSpec};
use crate::config::Config;
use crate::dsp::spectrum::n_log_bins;
use crate::dsp::{DetEvent, Detector, DetectorParams, Templates};
use crate::hotkeys::{self, BindSpec};
use crate::keys::capture::{CaptureHandle, CaptureMsg};
use crate::keys::layout::ReverseLayout;
use crate::keys::{self, KeyCmd, KeySent};
use crate::midi::ports;
use crate::notes::{NoteEvent, Source, NOTE_MAX, NOTE_MIN, NUM_KEYS};
use crate::profiles::{now_secs, Profile, ProfileStore};

pub enum AnaCmd {
    Input(rtrb::Consumer<f32>, u32),
    Templates(Arc<Templates>, u8, u8),
    Params(DetectorParams),
    Suppress(u8, f32),
    CalibStart(CalibSpec, Arc<Templates>),
    Calib(CalibAction),
    CalibBuild(Arc<Templates>, Sender<Option<CalibResult>>),
}

#[derive(Serialize, Clone, Default, Debug)]
pub struct Status {
    pub mic: Option<String>,
    pub mic_sr: u32,
    pub mic_error: Option<String>,
    pub out: Option<String>,
    pub out_error: Option<String>,
    /// second output for friends (voice chat)
    pub friends_out: Option<String>,
    pub friends_error: Option<String>,
    /// the voice mic mixed into it
    pub friends_mic: Option<String>,
    pub samples_ready: bool,
    pub templates_ready: bool,
    pub profile_name: String,
    pub qwerty_enabled: bool,
    pub target_ok: bool,
    pub fg_exe: String,
    pub midi_out: Option<String>,
    pub midi_out_error: Option<String>,
    pub midi_in: Option<String>,
    pub midi_in_error: Option<String>,
    pub calibrating: bool,
    pub cpu: f32,
}

#[derive(Serialize, Clone)]
struct Meter {
    db: f32,
    act: Vec<u8>,
    onset: bool,
    /// Input clipped during the last second.
    clip: bool,
}

/// Finished calibration: templates plus the raw audio it was built from.
pub struct CalibResult {
    tpl: Templates,
    spec: CalibSpec,
    recorded: usize,
    sr: u32,
    noise: Vec<f32>,
    keys: Vec<(u8, Vec<f32>)>,
}

pub struct Engine {
    pub app: AppHandle,
    cfg: RwLock<Arc<Config>>,
    cfg_path: PathBuf,
    pub start: Instant,
    out_tx: Sender<OutMsg>,
    out_rx: Receiver<OutMsg>,
    out_stream: Mutex<Option<AudioOut>>,
    mic: Mutex<Option<MicStream>>,
    monitor: Arc<Monitor>,
    /// main output's sound -> friends' output
    mirror: Arc<Monitor>,
    /// voice mic -> friends' output
    voice: Arc<Monitor>,
    friends_out: Mutex<Option<AudioOut>>,
    voice_in: Mutex<Option<MicStream>>,
    ana_tx: Sender<AnaCmd>,
    router_tx: Sender<NoteEvent>,
    keys_tx: Sender<KeyCmd>,
    capture: CaptureHandle,
    midi_out: Mutex<Option<midir::MidiOutputConnection>>,
    midi_in: Mutex<Option<midir::MidiInputConnection<()>>>,
    bank: Mutex<Option<Arc<SampleBank>>>,
    default_tpl: Mutex<Option<Arc<Templates>>>,
    pub profiles: Mutex<ProfileStore>,
    pub status: Mutex<Status>,
    calibrating: AtomicBool,
    cpu: Mutex<f32>,
    last_hotkey: Mutex<Option<(String, Instant)>>,
}

/// Longest a game key is held by auto-play with «Удержание нот», in song seconds
/// (about the length of a short melody note on screen; longer notes are cut there).
const AUTO_HOLD_SONG_SECS: f64 = 0.4;

fn samples_dir(app: &AppHandle) -> PathBuf {
    if let Ok(r) = app.path().resource_dir() {
        for c in [r.join("resources").join("samples"), r.join("samples")] {
            if c.is_dir() {
                return c;
            }
        }
    }
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("resources").join("samples")
}

/// The learning tab's input setting ("mic" | "midi" | "keyboard") against a note's source.
fn learn_src_matches(setting: &str, src: Source) -> bool {
    match setting {
        "mic" => src == Source::Mic,
        "midi" => src == Source::Midi,
        _ => false,
    }
}

fn src_matches(setting: &str, src: Source) -> bool {
    match setting {
        "midi" => src == Source::Midi,
        _ => src == Source::Mic,
    }
}

/// Whether global PC keyboard capture (playing directly in the game window) should run.
fn should_capture_keys(cfg: &Config) -> bool {
    cfg.tab == "learn" && cfg.learn.input == "keyboard" && cfg.learn.send_keys
}

/// On the Learn tab, `send_keys` and `send_auto` gate outgoing keys independently
/// (and F8 toggles `learn.send_keys`), so `keys::spawn` stays enabled there; on QWERTY,
/// `qwerty.enabled` is the master pause switch.
fn keys_enabled_for(cfg: &Config) -> bool {
    if cfg.tab == "learn" { true } else { cfg.qwerty.enabled }
}

impl Engine {
    pub fn start(app: AppHandle) -> Arc<Engine> {
        let cfg_dir = app.path().app_config_dir().unwrap_or_else(|_| PathBuf::from("."));
        let cfg_path = cfg_dir.join("config.json");
        let cfg = Config::load(&cfg_path);
        let profiles = ProfileStore::open(&cfg_dir.join("profiles"));
        let (out_tx, out_rx) = crossbeam_channel::unbounded();
        let (ana_tx, ana_rx) = crossbeam_channel::unbounded();
        let (router_tx, router_rx) = crossbeam_channel::unbounded::<NoteEvent>();

        let app_k = app.clone();
        let mut init_qwerty = cfg.qwerty.clone();
        init_qwerty.enabled = keys_enabled_for(&cfg);
        let keys_tx = keys::spawn(init_qwerty, move |k: KeySent| {
            let _ = app_k.emit("key-sent", k);
        });
        let (capture, capture_rx) = keys::capture::spawn();
        capture.set_active(should_capture_keys(&cfg));

        let engine = Arc::new(Engine {
            app: app.clone(),
            cfg: RwLock::new(Arc::new(cfg)),
            cfg_path,
            start: Instant::now(),
            out_tx,
            out_rx,
            out_stream: Mutex::new(None),
            mic: Mutex::new(None),
            monitor: Monitor::new(),
            mirror: Monitor::new(),
            voice: Monitor::new(),
            friends_out: Mutex::new(None),
            voice_in: Mutex::new(None),
            ana_tx,
            router_tx,
            keys_tx,
            capture,
            midi_out: Mutex::new(None),
            midi_in: Mutex::new(None),
            bank: Mutex::new(None),
            default_tpl: Mutex::new(None),
            profiles: Mutex::new(profiles),
            status: Mutex::new(Status::default()),
            calibrating: AtomicBool::new(false),
            cpu: Mutex::new(0.0),
            last_hotkey: Mutex::new(None),
        });

        // analysis thread
        {
            let e = engine.clone();
            std::thread::Builder::new().name("analysis".into()).spawn(move || e.analysis_loop(ana_rx)).ok();
        }
        // router thread
        {
            let e = engine.clone();
            std::thread::Builder::new()
                .name("router".into())
                .spawn(move || {
                    while let Ok(ev) = router_rx.recv() {
                        e.route(ev);
                    }
                })
                .ok();
        }
        // global PC keyboard capture consumer (Learn + Keyboard + send_keys + F8)
        {
            let e = engine.clone();
            std::thread::Builder::new().name("key-capture-rx".into()).spawn(move || e.capture_loop(capture_rx)).ok();
        }
        // status thread
        {
            let e = engine.clone();
            std::thread::Builder::new()
                .name("status".into())
                .spawn(move || loop {
                    std::thread::sleep(Duration::from_millis(300));
                    e.refresh_status();
                })
                .ok();
        }

        engine.open_output();
        engine.open_mic();
        engine.open_friends();
        engine.connect_midi_out();
        engine.connect_midi_in();

        // samples + default templates (takes a moment)
        {
            let e = engine.clone();
            std::thread::Builder::new().name("init".into()).spawn(move || e.init_sound()).ok();
        }
        engine
    }

    pub fn config(&self) -> Arc<Config> {
        self.cfg.read().clone()
    }

    pub fn now(&self) -> f64 {
        self.start.elapsed().as_secs_f64()
    }

    // ---------------------------------------------------------------- init

    fn init_sound(self: &Arc<Self>) {
        let dir = samples_dir(&self.app);
        match SampleBank::load_dir(&dir) {
            Ok(bank) => {
                let bank = Arc::new(bank);
                *self.bank.lock() = Some(bank.clone());
                let _ = self.out_tx.send(OutMsg::Bank(bank));
                self.status.lock().samples_ready = true;
            }
            Err(e) => {
                eprintln!("[init] samples: {e}");
            }
        }
        self.rebuild_default_templates();
        let id = self.config().active_profile.clone();
        self.apply_profile(&id);
    }

    fn rebuild_default_templates(&self) {
        let sr = match self.status.lock().mic_sr { 0 => 48000.0, s => s as f32 };
        let a4 = self.config().detector.a4;
        let bank = self.bank.lock().clone();
        let t = match bank {
            Some(b) => Templates::from_renders(sr, a4, |n, v| render_note(&b, n, v, 0.4, sr)),
            None => Templates::synthetic(a4),
        };
        *self.default_tpl.lock() = Some(Arc::new(t));
        self.status.lock().templates_ready = true;
    }

    /// Load and activate an instrument preset ("default" = built-in piano).
    pub fn apply_profile(&self, id: &str) {
        let Some(base) = self.default_tpl.lock().clone() else { return };
        let cfg = self.config();
        let (mut lo, mut hi) = (cfg.detector.note_lo.max(NOTE_MIN), cfg.detector.note_hi.min(NOTE_MAX));
        let (tpl, name) = if id == "default" {
            (base, "Рояль (по умолчанию)".to_string())
        } else {
            let store = self.profiles.lock();
            match (store.get(id).cloned(), store.load_templates(id)) {
                (Some(p), Ok(t)) => {
                    lo = lo.max(p.lo);
                    hi = hi.min(p.hi);
                    (Arc::new(t), p.name)
                }
                _ => (base, "Рояль (по умолчанию)".to_string()),
            }
        };
        let _ = self.ana_tx.send(AnaCmd::Templates(tpl, lo, hi.max(lo)));
        self.status.lock().profile_name = name;
    }

    // ---------------------------------------------------------------- audio devices

    pub fn open_output(&self) {
        *self.out_stream.lock() = None;
        let cfg = self.config();
        let bank = self.bank.lock().clone();
        // drain stale messages
        while self.out_rx.try_recv().is_ok() {}
        self.monitor.set(cfg.monitor_on(), cfg.monitor_volume);
        match output::open_output(cfg.audio_output.as_deref(), bank, self.out_rx.clone(), cfg.piano_level(), self.monitor.clone(), self.mirror.clone()) {
            Ok(o) => {
                let mut st = self.status.lock();
                st.out = Some(o.name.clone());
                st.out_error = None;
                drop(st);
                *self.out_stream.lock() = Some(o);
                self.synth(SynthCmd::Ring(cfg.ring_secs()));
            }
            Err(e) => {
                let mut st = self.status.lock();
                st.out = None;
                st.out_error = Some(e.to_string());
            }
        }
    }

    pub fn open_mic(&self) {
        *self.mic.lock() = None;
        let cfg = self.config();
        let name = cfg.audio_input.as_deref();
        let sr = input::device_rate(name).unwrap_or(48000);
        let make = || rtrb::RingBuffer::<f32>::new((sr as usize).max(48000) * 2);
        let (prod, cons) = make();
        let mode = input::ChannelMode::from_setting(&cfg.input_channel);
        let mon = Some(self.monitor.clone());
        let res = match input::open_input(name, prod, mode, mon.clone()) {
            Ok(m) => Ok((m, cons)),
            Err(_) => {
                let (prod, cons) = make();
                input::open_input_default_buffer(name, prod, mode, mon).map(|m| (m, cons))
            }
        };
        match res {
            Ok((m, cons)) => {
                let old_sr = self.status.lock().mic_sr;
                {
                    let mut st = self.status.lock();
                    st.mic = Some(m.name.clone());
                    st.mic_sr = m.sr;
                    st.mic_error = None;
                }
                self.monitor.set_input_rate(m.sr);
                let _ = self.ana_tx.send(AnaCmd::Input(cons, m.sr));
                *self.mic.lock() = Some(m);
                if old_sr != 0 && old_sr != sr && self.default_tpl.lock().is_some() {
                    self.rebuild_default_templates();
                    let id = self.config().active_profile.clone();
                    self.apply_profile(&id);
                }
            }
            Err(e) => {
                let mut st = self.status.lock();
                st.mic = None;
                st.mic_error = Some(e.to_string());
            }
        }
    }

    /// Second output for friends + the voice mic mixed into it (both off when no device is set).
    pub fn open_friends(&self) {
        *self.voice_in.lock() = None;
        *self.friends_out.lock() = None;
        let cfg = self.config();
        {
            let mut st = self.status.lock();
            st.friends_out = None;
            st.friends_error = None;
            st.friends_mic = None;
        }
        self.mirror.set(false, cfg.friends_volume);
        self.voice.set(false, cfg.friends_mic_volume);
        let Some(name) = cfg.friends_output.as_deref() else { return };
        match output::open_mix_output(name, &[self.mirror.clone(), self.voice.clone()]) {
            Ok(o) => {
                self.status.lock().friends_out = Some(o.name.clone());
                *self.friends_out.lock() = Some(o);
                self.mirror.set(true, cfg.friends_volume);
            }
            Err(e) => {
                self.status.lock().friends_error = Some(format!("audio output: {e}"));
                return;
            }
        }
        if cfg.friends_mic {
            match input::open_tap(cfg.friends_mic_input.as_deref(), self.voice.clone()) {
                Ok(m) => {
                    self.status.lock().friends_mic = Some(m.name.clone());
                    *self.voice_in.lock() = Some(m);
                    self.voice.set(true, cfg.friends_mic_volume);
                }
                Err(e) => self.status.lock().friends_error = Some(format!("voice mic: {e}")),
            }
        }
    }

    // ---------------------------------------------------------------- MIDI ports

    pub fn connect_midi_out(&self) {
        let cfg = self.config();
        let mut slot = self.midi_out.lock();
        if let Some(c) = slot.take() {
            c.close();
        }
        let mut st = self.status.lock();
        st.midi_out = None;
        st.midi_out_error = None;
        if let Some(name) = cfg.midi.out_port.clone() {
            match ports::connect_output(&name) {
                Ok(c) => {
                    *slot = Some(c);
                    st.midi_out = Some(name);
                }
                Err(e) => st.midi_out_error = Some(e.to_string()),
            }
        }
    }

    pub fn connect_midi_in(&self) {
        let cfg = self.config();
        let mut slot = self.midi_in.lock();
        if let Some(c) = slot.take() {
            c.close();
        }
        let mut st = self.status.lock();
        st.midi_in = None;
        st.midi_in_error = None;
        if let Some(name) = cfg.midi_in_port.clone() {
            let tx = self.router_tx.clone();
            let out_tx = self.out_tx.clone();
            let start = self.start;
            let res = ports::connect_input(&name, move |msg| {
                if msg.len() < 3 {
                    return;
                }
                let kind = msg[0] & 0xF0;
                let t = start.elapsed().as_secs_f64();
                match kind {
                    0x90 if msg[2] > 0 => {
                        let _ = tx.send(NoteEvent { on: true, note: msg[1], vel: msg[2], src: Source::Midi, t });
                    }
                    0x80 | 0x90 => {
                        let _ = tx.send(NoteEvent { on: false, note: msg[1], vel: 0, src: Source::Midi, t });
                    }
                    0xB0 if msg[1] == 64 => {
                        let _ = out_tx.send(OutMsg::Cmd(SynthCmd::Sustain(msg[2] >= 64)));
                    }
                    _ => {}
                }
            });
            match res {
                Ok(c) => {
                    *slot = Some(c);
                    st.midi_in = Some(name);
                }
                Err(e) => st.midi_in_error = Some(e.to_string()),
            }
        }
    }

    fn midi_send(&self, cfg: &Config, on: bool, note: u8, vel: u8) {
        if let Some(c) = self.midi_out.lock().as_mut() {
            let n = (note as i32 + cfg.midi.transpose).clamp(0, 127) as u8;
            let ch = cfg.midi.channel.min(15);
            let v = if cfg.midi.velocity == "fixed" { cfg.midi.fixed_velocity } else { vel };
            let msg = if on { [0x90 | ch, n, v.clamp(1, 127)] } else { [0x80 | ch, n, 0] };
            let _ = c.send(&msg);
        }
    }

    fn midi_all_off(&self) {
        if let Some(c) = self.midi_out.lock().as_mut() {
            for ch in 0..16u8 {
                let _ = c.send(&[0xB0 | ch, 123, 0]);
            }
        }
    }

    // ---------------------------------------------------------------- routing


    /// A note the learning tab plays by itself (listen mode / the other hand). With
    /// "auto-play to the game" on and the game in front, it is pressed in the game instead
    /// of sounding on the built-in piano (the game makes the sound, no double attack).
    pub fn auto_note(&self, on: bool, note: u8, vel: u8) {
        let cfg = self.config();
        let to_game = cfg.tab == "learn" && cfg.learn.send_auto && keys::target_ok(&cfg.qwerty).0;
        if on {
            if to_game {
                let cmd = if cfg.learn.auto_sustain {
                    // the cap is in song time: at a slower tempo the note is held longer, as it looks
                    let ms = (AUTO_HOLD_SONG_SECS / cfg.learn.speed.max(0.1) as f64 * 1000.0) as u32;
                    KeyCmd::Hold(note, ms)
                } else {
                    KeyCmd::On(note)
                };
                let _ = self.keys_tx.send(cmd);
            } else {
                self.synth(SynthCmd::On { note, vel });
            }
        } else {
            // release on both paths: the note may have started on the other one
            if cfg.learn.send_auto {
                let _ = self.keys_tx.send(KeyCmd::Off(note));
            }
            self.synth(SynthCmd::Off { note });
        }
    }

    /// Stop everything the learning tab started (pause / stop / seek).
    pub fn auto_all_off(&self) {
        self.synth(SynthCmd::AllOff);
        let cfg = self.config();
        if cfg.tab == "learn" && (cfg.learn.send_auto || cfg.learn.send_keys) {
            let _ = self.keys_tx.send(KeyCmd::AllUp);
        }
    }

    pub fn send_ui_note(&self, on: bool, note: u8, vel: u8) {
        let _ = self.router_tx.send(NoteEvent { on, note, vel, src: Source::Ui, t: self.now() });
    }

    pub fn synth(&self, cmd: SynthCmd) {
        let _ = self.out_tx.send(OutMsg::Cmd(cmd));
    }

    fn route(&self, ev: NoteEvent) {
        let _ = self.app.emit("note", ev);
        let cfg = self.config();
        match cfg.tab.as_str() {
            "qwerty" if src_matches(&cfg.qwerty.source, ev.src) => {
                let _ = self.keys_tx.send(if ev.on { KeyCmd::On(ev.note) } else { KeyCmd::Off(ev.note) });
                // hear the built-in piano play what the instrument plays (clicks sound anyway, below)
                if cfg.qwerty.local_sound && ev.src != Source::Ui {
                    if ev.on {
                        self.synth(SynthCmd::On { note: ev.note, vel: ev.vel });
                        if ev.src == Source::Mic {
                            // don't re-detect our own speaker output
                            let _ = self.ana_tx.send(AnaCmd::Suppress(ev.note, 400.0));
                        }
                    } else {
                        self.synth(SynthCmd::Off { note: ev.note });
                    }
                }
            }
            // Learning while the game listens: the notes the player plays also go to the game.
            // Only from the instrument (mic / MIDI), never from the on-screen or PC keyboard.
            "learn" if cfg.learn.send_keys && learn_src_matches(&cfg.learn.input, ev.src) => {
                let _ = self.keys_tx.send(if ev.on { KeyCmd::On(ev.note) } else { KeyCmd::Off(ev.note) });
            }
            "midi" if src_matches(&cfg.midi.source, ev.src) => {
                self.midi_send(&cfg, ev.on, ev.note, ev.vel);
                if cfg.midi.local_sound && ev.src != Source::Ui {
                    if ev.on {
                        self.synth(SynthCmd::On { note: ev.note, vel: ev.vel });
                        if ev.src == Source::Mic {
                            // don't re-detect our own speaker output
                            let _ = self.ana_tx.send(AnaCmd::Suppress(ev.note, 400.0));
                        }
                    } else {
                        self.synth(SynthCmd::Off { note: ev.note });
                    }
                }
            }
            _ => {}
        }
        let sound = match ev.src {
            Source::Ui => true,
            Source::Midi => cfg.tab == "learn" && cfg.learn.input_sound,
            // Game window plays its own piano sound; avoid doubling it.
            Source::Key => false,
            Source::Mic => false,
        };
        if sound {
            self.synth(if ev.on { SynthCmd::On { note: ev.note, vel: ev.vel } } else { SynthCmd::Off { note: ev.note } });
        }
    }

    // ---------------------------------------------------------------- config

    pub fn set_config(&self, new: Config) -> Arc<Config> {
        let old = self.config();
        let new = Arc::new(new);
        *self.cfg.write() = new.clone();
        new.save(&self.cfg_path);

        if old.audio_input != new.audio_input || old.input_channel != new.input_channel {
            self.open_mic();
        }
        if old.audio_output != new.audio_output {
            self.open_output();
        }
        if old.friends_output != new.friends_output || old.friends_mic != new.friends_mic || old.friends_mic_input != new.friends_mic_input {
            self.open_friends();
        } else {
            if (old.friends_volume - new.friends_volume).abs() > 1e-4 {
                self.mirror.set(self.friends_out.lock().is_some(), new.friends_volume);
            }
            if (old.friends_mic_volume - new.friends_mic_volume).abs() > 1e-4 {
                self.voice.set(self.voice_in.lock().is_some(), new.friends_mic_volume);
            }
        }
        if (old.piano_level() - new.piano_level()).abs() > 1e-4 {
            self.synth(SynthCmd::Volume(new.piano_level()));
        }
        if (old.ring_secs() - new.ring_secs()).abs() > 1e-4 {
            self.synth(SynthCmd::Ring(new.ring_secs()));
        }
        if old.always_on_top != new.always_on_top {
            self.apply_always_on_top();
        }
        if old.monitor_on() != new.monitor_on() || (old.monitor_volume - new.monitor_volume).abs() > 1e-4 {
            self.monitor.set(new.monitor_on(), new.monitor_volume);
        }
        if serde_json::to_string(&old.detector).ok() != serde_json::to_string(&new.detector).ok() {
            let _ = self.ana_tx.send(AnaCmd::Params(new.detector.clone()));
            if (old.detector.a4 - new.detector.a4).abs() > 0.01 {
                self.rebuild_default_templates();
            }
            if old.detector.note_lo != new.detector.note_lo || old.detector.note_hi != new.detector.note_hi || (old.detector.a4 - new.detector.a4).abs() > 0.01 {
                self.apply_profile(&new.active_profile);
            }
        }
        if serde_json::to_string(&old.qwerty).ok() != serde_json::to_string(&new.qwerty).ok() || old.tab != new.tab {
            let mut q = new.qwerty.clone();
            q.enabled = keys_enabled_for(&new);
            let _ = self.keys_tx.send(KeyCmd::Config(q));
        }
        if old.midi.out_port != new.midi.out_port {
            self.midi_all_off();
            self.connect_midi_out();
        }
        if old.midi_in_port != new.midi_in_port {
            self.connect_midi_in();
        }
        if old.active_profile != new.active_profile {
            self.apply_profile(&new.active_profile);
        }
        let learn_keys_stopped = old.tab == "learn"
            && ((old.learn.send_keys && (new.tab != "learn" || !new.learn.send_keys)) || (old.learn.send_auto && (new.tab != "learn" || !new.learn.send_auto)));
        if learn_keys_stopped {
            let _ = self.keys_tx.send(KeyCmd::AllUp);
        }
        if old.tab != new.tab {
            if old.tab == "qwerty" {
                let _ = self.keys_tx.send(KeyCmd::AllUp);
            }
            if old.tab == "midi" {
                self.midi_all_off();
                self.synth(SynthCmd::AllOff);
            }
        }
        self.capture.set_active(should_capture_keys(&new));
        new
    }

    pub fn set_hotkeys(&self, binds: Vec<BindSpec>, passthrough: bool) {
        self.capture.set_hotkeys(binds, passthrough);
    }

    pub fn set_hotkeys_suspended(&self, on: bool) {
        self.capture.set_suspended(on);
    }

    /// Fire a hotkey action from either the global WH_KEYBOARD_LL hook (external windows)
    /// or the in-app DOM keydown listener (when WebView2 has focus). A short dedup window
    /// guarantees a single physical press never triggers twice if both paths report it.
    pub fn trigger_hotkey(&self, id: &str) {
        let mut last = self.last_hotkey.lock();
        let now = Instant::now();
        if let Some((prev_id, prev_t)) = last.as_ref() {
            if prev_id == id && now.duration_since(*prev_t) < Duration::from_millis(60) {
                return;
            }
        }
        *last = Some((id.to_string(), now));
        drop(last);
        hotkeys::on_triggered(&self.app, self, id);
    }

    fn capture_loop(&self, rx: Receiver<CaptureMsg>) {
        let mut held = [0u8; 128];
        let mut layout_name = String::new();
        let mut rev = ReverseLayout::new("roblox61");

        let release_all = |held: &mut [u8; 128]| {
            let t = self.now();
            for slot in held.iter_mut() {
                if *slot != 0 {
                    let note = *slot;
                    *slot = 0;
                    let _ = self.router_tx.send(NoteEvent { on: false, note, vel: 0, src: Source::Key, t });
                }
            }
            self.capture.set_any_held(false);
        };

        while let Ok(msg) = rx.recv() {
            match msg {
                CaptureMsg::ReleaseAll => release_all(&mut held),
                CaptureMsg::Hotkey(id) => self.trigger_hotkey(id),
                CaptureMsg::Key(k) => {
                    let idx = k.vk as usize;
                    if idx >= held.len() {
                        continue;
                    }
                    if k.down {
                        // Auto-repeat while key is already held.
                        if held[idx] != 0 {
                            continue;
                        }
                        let cfg = self.config();
                        if !should_capture_keys(&cfg) || !keys::target_ok(&cfg.qwerty).0 {
                            continue;
                        }
                        if layout_name != cfg.qwerty.layout {
                            layout_name.clone_from(&cfg.qwerty.layout);
                            rev = ReverseLayout::new(&layout_name);
                        }
                        if let Some(note) = rev.lookup(k.vk, k.shift, k.ctrl) {
                            held[idx] = note;
                            self.capture.set_any_held(true);
                            let _ = self.router_tx.send(NoteEvent { on: true, note, vel: 96, src: Source::Key, t: self.now() });
                        }
                    } else if held[idx] != 0 {
                        let note = held[idx];
                        held[idx] = 0;
                        self.capture.set_any_held(held.iter().any(|&n| n != 0));
                        let _ = self.router_tx.send(NoteEvent { on: false, note, vel: 0, src: Source::Key, t: self.now() });
                    }
                }
            }
        }
        release_all(&mut held);
    }

    /// Pin the main window above other windows (or release it) as configured.
    pub fn apply_always_on_top(&self) {
        if let Some(w) = self.app.get_webview_window("main") {
            let _ = w.set_always_on_top(self.config().always_on_top);
        }
    }

    pub fn toggle_qwerty(&self) -> bool {
        let mut c = (*self.config()).clone();
        c.qwerty.enabled = !c.qwerty.enabled;
        let en = c.qwerty.enabled;
        let cfg = self.set_config(c);
        let _ = self.app.emit("config", (*cfg).clone());
        self.refresh_status();
        en
    }

    /// Global hotkey (default F8): on the Learn tab toggles «Send to game» (`learn.send_keys`)
    /// directly while leaving auto-play independent; on other tabs pauses/resumes QWERTY.
    pub fn toggle_game_hotkey(&self) {
        let mut c = (*self.config()).clone();
        if c.tab == "learn" {
            c.learn.send_keys = !c.learn.send_keys;
            let cfg = self.set_config(c);
            let _ = self.app.emit("config", (*cfg).clone());
            self.refresh_status();
        } else {
            self.toggle_qwerty();
        }
    }

    fn refresh_status(&self) {
        let cfg = self.config();
        let (ok, exe) = keys::target_ok(&cfg.qwerty);
        let mut st = self.status.lock();
        st.qwerty_enabled = cfg.qwerty.enabled;
        st.target_ok = ok;
        st.fg_exe = exe;
        st.calibrating = self.calibrating.load(Ordering::Relaxed);
        st.cpu = *self.cpu.lock();
        let snapshot = st.clone();
        drop(st);
        let _ = self.app.emit("status", snapshot);
    }

    // ---------------------------------------------------------------- calibration

    pub fn calib_start(&self, spec: CalibSpec) -> Result<(), String> {
        let base = self.default_tpl.lock().clone().ok_or("Эталоны ещё загружаются, подожди секунду")?;
        if self.mic.lock().is_none() {
            return Err("Микрофон не подключён".into());
        }
        self.calibrating.store(true, Ordering::Relaxed);
        let _ = self.keys_tx.send(KeyCmd::AllUp);
        let _ = self.ana_tx.send(AnaCmd::CalibStart(spec, base));
        Ok(())
    }

    pub fn calib_action(&self, a: CalibAction) {
        if a == CalibAction::Cancel {
            self.calibrating.store(false, Ordering::Relaxed);
        }
        let _ = self.ana_tx.send(AnaCmd::Calib(a));
    }

    pub fn calib_save(&self, name: String) -> Result<Profile, String> {
        let base = self.default_tpl.lock().clone().ok_or("нет эталонов")?;
        let (tx, rx) = crossbeam_channel::bounded(1);
        let _ = self.ana_tx.send(AnaCmd::CalibBuild(base, tx));
        let res = rx.recv_timeout(Duration::from_secs(10)).map_err(|_| "нет ответа от анализатора".to_string())?;
        let CalibResult { mut tpl, spec, recorded, sr, noise, keys } = res.ok_or("Не записано ни одной клавиши")?;
        let mic = self.status.lock().mic.clone().unwrap_or_default();
        tpl.device = mic.clone();
        let name = if name.trim().is_empty() { spec.name.clone() } else { name };
        let p = Profile {
            id: ProfileStore::new_id(),
            name: if name.trim().is_empty() { "Мой инструмент".into() } else { name.trim().chars().take(60).collect() },
            created: now_secs(),
            mic,
            lo: spec.lo,
            hi: spec.hi,
            recorded,
            quick: spec.step > 1,
            a4: tpl.a4,
        };
        {
            let mut store = self.profiles.lock();
            store.add(p.clone(), &tpl).map_err(|e| e.to_string())?;
            // raw audio next to the preset, so it can be rebuilt with better analysis later
            if let Err(e) = store.save_recordings(&p.id, sr, &noise, &keys) {
                eprintln!("[calib] could not save recordings: {e}");
            }
        }
        self.calibrating.store(false, Ordering::Relaxed);
        let mut c = (*self.config()).clone();
        c.active_profile = p.id.clone();
        let cfg = self.set_config(c);
        let _ = self.app.emit("config", (*cfg).clone());
        Ok(p)
    }

    // ---------------------------------------------------------------- analysis thread

    fn analysis_loop(self: Arc<Self>, rx: Receiver<AnaCmd>) {
        let mut cons: Option<rtrb::Consumer<f32>> = None;
        let mut sr: u32 = 48000;
        let mut tpl: Option<Arc<Templates>> = None;
        let mut range = (NOTE_MIN, NOTE_MAX);
        let mut params = self.config().detector.clone();
        let mut det: Option<Detector> = None;
        let mut calib: Option<CalibSession> = None;
        let mut buf: Vec<f32> = Vec::with_capacity(4096);
        let mut events: Vec<DetEvent> = Vec::new();
        let mut last_meter = Instant::now();
        let mut onset_seen = false;
        let mut clip_at: Option<Instant> = None;
        let mut busy = Duration::ZERO;
        let mut busy_window = Instant::now();

        let rebuild = |sr: u32, tpl: &Option<Arc<Templates>>, params: &DetectorParams, range: (u8, u8)| -> Option<Detector> {
            let t = tpl.as_ref()?;
            let mut p = params.clone();
            p.note_lo = p.note_lo.max(range.0);
            p.note_hi = p.note_hi.min(range.1).max(p.note_lo);
            Some(Detector::new(sr as f32, t, p))
        };

        loop {
            while let Ok(cmd) = rx.try_recv() {
                match cmd {
                    AnaCmd::Input(c, s) => {
                        cons = Some(c);
                        // new device: fresh detector (re-learns the room noise)
                        sr = s;
                        det = rebuild(sr, &tpl, &params, range);
                    }
                    AnaCmd::Templates(t, lo, hi) => {
                        tpl = Some(t);
                        range = (lo, hi);
                        det = rebuild(sr, &tpl, &params, range);
                    }
                    AnaCmd::Params(p) => {
                        params = p;
                        if let Some(d) = det.as_mut() {
                            let mut p2 = params.clone();
                            p2.note_lo = p2.note_lo.max(range.0);
                            p2.note_hi = p2.note_hi.min(range.1).max(p2.note_lo);
                            d.params = p2;
                        }
                    }
                    AnaCmd::Suppress(n, ms) => {
                        if let Some(d) = det.as_mut() {
                            d.suppress(n, ms);
                        }
                    }
                    AnaCmd::CalibStart(spec, base) => {
                        let s = CalibSession::new(spec, sr as f32, params.a4, (*base).clone(), n_log_bins());
                        let _ = self.app.emit("calib", s.update());
                        calib = Some(s);
                        if let Some(d) = det.as_mut() {
                            let mut off = Vec::new();
                            d.release_all(&mut off);
                            self.forward(&off);
                        }
                    }
                    AnaCmd::Calib(a) => {
                        if let Some(s) = calib.as_mut() {
                            let u = s.action(a);
                            let _ = self.app.emit("calib", u);
                        }
                        if a == CalibAction::Cancel {
                            calib = None;
                        }
                    }
                    AnaCmd::CalibBuild(base, reply) => {
                        let res = calib.as_ref().and_then(|s| {
                            s.build(&base).map(|tpl| {
                                let (noise, keys) = s.recordings();
                                CalibResult { tpl, spec: s.spec.clone(), recorded: s.recorded_count(), sr, noise, keys }
                            })
                        });
                        let _ = reply.send(res);
                        calib = None;
                    }
                }
            }

            let Some(c) = cons.as_mut() else {
                std::thread::sleep(Duration::from_millis(20));
                continue;
            };
            let avail = c.slots();
            if avail == 0 {
                std::thread::sleep(Duration::from_millis(1));
                continue;
            }
            let n = avail.min(4096);
            buf.clear();
            if let Ok(chunk) = c.read_chunk(n) {
                let (a, b) = chunk.as_slices();
                buf.extend_from_slice(a);
                buf.extend_from_slice(b);
                chunk.commit_all();
            }
            if buf.iter().any(|x| x.abs() > crate::calib::CLIP_LEVEL) {
                clip_at = Some(Instant::now());
            }
            let Some(d) = det.as_mut() else { continue };
            let t0 = Instant::now();
            let hop = d.hop();
            // feed in hop-sized pieces so per-hop flags (onset) can be observed
            let mut pos = 0;
            let mut level_peak = 0.0f32;
            while pos < buf.len() {
                let start = pos;
                let end = (pos + hop).min(buf.len());
                events.clear();
                d.process(&buf[start..end], &mut events);
                pos = end;
                level_peak = level_peak.max(d.rms);
                if d.onset_fired {
                    onset_seen = true;
                }
                if let Some(s) = calib.as_mut() {
                    if let Some(u) = s.feed(&buf[start..end], d.onset_fired, d.rms, d.raw_spectrum()) {
                        let _ = self.app.emit("calib", u);
                    }
                } else if !events.is_empty() {
                    self.forward(&events);
                }
            }
            busy += t0.elapsed();
            if busy_window.elapsed() > Duration::from_secs(1) {
                *self.cpu.lock() = busy.as_secs_f32() / busy_window.elapsed().as_secs_f32();
                busy = Duration::ZERO;
                busy_window = Instant::now();
            }
            if last_meter.elapsed() > Duration::from_millis(25) {
                last_meter = Instant::now();
                let rel: Vec<u8> = (0..NUM_KEYS).map(|i| ((d.relative_activation(i)).sqrt() * 200.0).clamp(0.0, 255.0) as u8).collect();
                let clip = clip_at.is_some_and(|t| t.elapsed() < Duration::from_secs(1));
                let _ = self.app.emit("meter", Meter { db: 20.0 * level_peak.max(1e-6).log10(), act: rel, onset: onset_seen, clip });
                onset_seen = false;
            }
        }
    }

    fn forward(&self, evs: &[DetEvent]) {
        let t = self.now();
        // muted mic: no new notes; releases still pass so nothing stays held
        let muted = self.config().mic_muted;
        for e in evs {
            let ev = match *e {
                DetEvent::On { .. } if muted => continue,
                DetEvent::On { note, vel, .. } => NoteEvent { on: true, note, vel, src: Source::Mic, t },
                DetEvent::Off { note, .. } => NoteEvent { on: false, note, vel: 0, src: Source::Mic, t },
            };
            let _ = self.router_tx.send(ev);
        }
    }
}
