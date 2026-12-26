use serde::{Deserialize, Serialize};

/// Lowest / highest key of an 88-key piano (A0 .. C8).
pub const NOTE_MIN: u8 = 21;
pub const NOTE_MAX: u8 = 108;
pub const NUM_KEYS: usize = 88;

const NAMES: [&str; 12] = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"];

pub fn note_name(n: u8) -> String {
    format!("{}{}", NAMES[(n % 12) as usize], (n as i32) / 12 - 1)
}

pub fn midi_to_hz(n: f32, a4: f32) -> f32 {
    a4 * 2f32.powf((n - 69.0) / 12.0)
}

pub fn is_black(n: u8) -> bool {
    matches!(n % 12, 1 | 3 | 6 | 8 | 10)
}

/// Where a note event came from.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    /// Detected from the microphone.
    Mic,
    /// A hardware MIDI input device.
    Midi,
    /// The app UI (on-screen piano / computer keyboard inside the app).
    Ui,
    /// Global PC keyboard capture while playing directly in the game window.
    Key,
}

#[derive(Clone, Copy, Debug, Serialize)]
pub struct NoteEvent {
    pub on: bool,
    pub note: u8,
    pub vel: u8,
    pub src: Source,
    /// Seconds since engine start.
    pub t: f64,
}
