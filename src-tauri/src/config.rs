//! Persistent user settings (JSON in the app config dir).

use serde::{Deserialize, Serialize};
use std::path::Path;

use crate::dsp::DetectorParams;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LearnConfig {
    /// "mic" | "midi" | "keyboard"
    pub input: String,
    /// "wait" | "free" | "listen"
    pub mode: String,
    /// "both" | "right" | "left"
    pub hands: String,
    pub speed: f32,
    /// "auto" | "none" | "notes" | "qwerty"
    pub labels: String,
    pub lookahead: f32,
    pub split_note: u8,
    /// Play the hand the user is not practising.
    pub play_other_hand: bool,
    pub metronome: bool,
    /// Sound for notes the user plays (only useful for keyboard / silent MIDI controllers).
    pub input_sound: bool,
    /// Also press the game keys for the notes the user plays (QWERTY layout, target
    /// windows and F8 pause come from the QWERTY settings).
    pub send_keys: bool,
    /// Notes the app plays by itself (listen mode, the other hand) also go to the game.
    pub send_auto: bool,
    /// Auto-play holds each game key for the note's length (capped, see `AUTO_HOLD_SONG_SECS`)
    /// instead of a short tap, so a game piano sustains it.
    pub auto_sustain: bool,
}

impl Default for LearnConfig {
    fn default() -> Self {
        LearnConfig {
            input: "mic".into(),
            mode: "wait".into(),
            hands: "both".into(),
            speed: 1.0,
            labels: "auto".into(),
            lookahead: 3.0,
            split_note: 60,
            play_other_hand: true,
            metronome: false,
            input_sound: true,
            send_keys: false,
            send_auto: false,
            auto_sustain: true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct QwertyConfig {
    /// "mic" | "midi"
    pub source: String,
    /// "roblox61" | "roblox88"
    pub layout: String,
    /// Learning picks 61 or 88 from the song: 88 when it has notes outside C2–C7.
    pub layout_auto: bool,
    /// "hold" | "tap"
    pub press: String,
    pub tap_ms: u32,
    /// "fold" | "skip"
    pub out_of_range: String,
    pub transpose: i32,
    /// "list" | "any"
    pub target_mode: String,
    pub targets: Vec<String>,
    pub enabled: bool,
    pub hotkey: String,
    /// The notes played on the instrument also sound on the built-in piano.
    pub local_sound: bool,
}

impl Default for QwertyConfig {
    fn default() -> Self {
        QwertyConfig {
            source: "mic".into(),
            layout: "roblox88".into(),
            layout_auto: true,
            press: "hold".into(),
            tap_ms: 35,
            out_of_range: "fold".into(),
            transpose: 0,
            target_mode: "any".into(),
            targets: Vec::new(),
            enabled: true,
            hotkey: "F8".into(),
            local_sound: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MidiConfig {
    /// "mic" | "midi"
    pub source: String,
    pub out_port: Option<String>,
    /// Play detected notes through the built-in piano (off by default: the real
    /// instrument already makes the sound, and the mic would hear it twice).
    pub local_sound: bool,
    /// "dynamic" | "fixed"
    pub velocity: String,
    pub fixed_velocity: u8,
    pub transpose: i32,
    pub channel: u8,
}

impl Default for MidiConfig {
    fn default() -> Self {
        MidiConfig { source: "mic".into(), out_port: None, local_sound: false, velocity: "dynamic".into(), fixed_velocity: 96, transpose: 0, channel: 0 }
    }
}

/// Global hotkeys (work while the game is in front). Empty string = not bound.
/// Format: tauri global-shortcut strings, e.g. "F3", "Ctrl+Alt+KeyP".
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Hotkeys {
    /// Learning: play / pause the song.
    pub learn_pause: String,
    /// Learning: tempo -5 %.
    pub learn_slower: String,
    /// Learning: tempo +5 %.
    pub learn_faster: String,
    /// When true, bound key presses also pass through to the active game/window.
    /// When false (default), bound keys are consumed by Micro-Piano only.
    pub passthrough: bool,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Hotkeys { learn_pause: "F3".into(), learn_slower: "F4".into(), learn_faster: "F5".into(), passthrough: false }
    }
}

/// Look of the note stage (Settings → «Вид»).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default)]
pub struct Visual {
    /// "neon" | "trail" | "simple"
    pub style: String,
    /// Glow of the notes, 0..1.5 (1 = as designed).
    pub glow: f32,
    /// How long note effects (dust, sparks) live and how high they float, 0.25..2.
    pub fx_len: f32,
    /// Spark amount: 0 few, 1 normal, 2 many.
    pub sparks: u8,
    /// Slowly drifting dust and stars behind the notes.
    pub bg_dust: bool,
    /// Glow of the pressed piano keys, 0..1.5.
    pub key_glow: f32,
    /// Haze, flashes and light above the keys, 0..1.5.
    pub fx_glow: f32,
    /// «Шлейф»: falling notes shed sparkles.
    pub note_particles: bool,
}

impl Default for Visual {
    fn default() -> Self {
        Visual { style: "neon".into(), glow: 1.0, fx_len: 1.0, sparks: 1, bg_dust: true, key_glow: 1.0, fx_glow: 1.0, note_particles: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// "auto" | "ru" | "en"
    pub language: String,
    /// "night" | "oled" ("light" is parked for now and reads as "night")
    pub theme: String,
    /// accent palette id
    pub accent: String,
    /// "learn" | "qwerty" | "midi" | "instruments"
    pub tab: String,
    pub audio_input: Option<String>,
    /// "auto" | "left" | "right" | "mix"
    pub input_channel: String,
    pub audio_output: Option<String>,
    /// MIDI input device (hardware keyboard) — used when a tab's source is "midi".
    pub midi_in_port: Option<String>,
    pub detector: DetectorParams,
    pub learn: LearnConfig,
    pub qwerty: QwertyConfig,
    pub midi: MidiConfig,
    pub library_dirs: Vec<String>,
    pub volume: f32,
    /// Built-in piano: notes keep ringing after the key is let go, like with the pedal down.
    pub sustain: bool,
    /// 0..1: how long they ring (see `ring_secs`).
    pub sustain_amount: f32,
    /// Play the input (mic / line-in) on the output, to hear a cable-connected keyboard.
    pub monitor: bool,
    pub monitor_volume: f32,
    /// Second output for friends (a virtual cable used as the mic in Discord etc.):
    /// the piano + synth sound goes there too. None = off.
    pub friends_output: Option<String>,
    /// Level of the piano + synth on that output.
    pub friends_volume: f32,
    /// Mix the player's own voice mic into the friends' output.
    pub friends_mic: bool,
    /// That mic (None = Windows default mic).
    pub friends_mic_input: Option<String>,
    pub friends_mic_volume: f32,
    /// Keep the window above other windows (e.g. over the game).
    pub always_on_top: bool,
    pub sfx: bool,
    /// Master switch of the built-in piano: off = silent everywhere in the app.
    pub piano_sound: bool,
    /// Mic muted (like Discord): nothing it hears becomes notes or is monitored.
    pub mic_muted: bool,
    pub sfx_volume: f32,
    pub active_profile: String,
    pub last_song: Option<String>,
    pub hotkeys: Hotkeys,
    /// Favourite songs (paths), most recently starred first.
    pub favorites: Vec<String>,
    /// MIDI folders the user trusts: dropped files go in without asking.
    pub trusted_dirs: Vec<String>,
    pub visual: Visual,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            language: "auto".into(),
            theme: "night".into(),
            accent: "aurora".into(),
            tab: "learn".into(),
            audio_input: None,
            input_channel: "auto".into(),
            audio_output: None,
            midi_in_port: None,
            detector: DetectorParams::default(),
            learn: LearnConfig::default(),
            qwerty: QwertyConfig::default(),
            midi: MidiConfig::default(),
            library_dirs: Vec::new(),
            volume: 0.8,
            sustain: false,
            sustain_amount: 0.5,
            monitor: false,
            monitor_volume: 0.8,
            friends_output: None,
            friends_volume: 1.0,
            friends_mic: true,
            friends_mic_input: None,
            friends_mic_volume: 1.0,
            always_on_top: false,
            sfx: true,
            piano_sound: true,
            mic_muted: false,
            sfx_volume: 0.5,
            active_profile: "default".into(),
            last_song: None,
            hotkeys: Hotkeys::default(),
            favorites: Vec::new(),
            trusted_dirs: Vec::new(),
            visual: Visual::default(),
        }
    }
}

impl Config {
    /// Volume the built-in piano actually plays at (0 when switched off).
    pub fn piano_level(&self) -> f32 {
        if self.piano_sound { self.volume } else { 0.0 }
    }

    /// Whether the input is played on the output (off while the mic is muted).
    pub fn monitor_on(&self) -> bool {
        self.monitor && !self.mic_muted
    }

    /// Extra seconds the built-in piano rings after a key is let go (0 when sustain is off).
    pub fn ring_secs(&self) -> f32 {
        if self.sustain {
            0.3 + self.sustain_amount.clamp(0.0, 1.0).powf(1.6) * 7.7
        } else {
            0.0
        }
    }

    pub fn load(path: &Path) -> Config {
        let mut c: Config = std::fs::read_to_string(path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default();
        // the light theme is parked until it gets its own note effects
        if c.theme == "light" {
            c.theme = "night".into();
        }
        c
    }

    pub fn save(&self, path: &Path) {
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, s).is_ok() {
                let _ = std::fs::rename(&tmp, path);
            }
        }
    }
}
