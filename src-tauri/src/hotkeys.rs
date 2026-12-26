//! Global hotkeys powered by the low-level keyboard hook (`keys::capture`).
//!
//! Unlike Windows `RegisterHotKey`, handling hotkeys in `WH_KEYBOARD_LL` gives us:
//! 1. Unmodified binds (F3/F4/F5/F8) still trigger even while physical Shift/Ctrl or
//!    auto-play's synthetic Shift/Ctrl is held (so Shift+F5 doesn't leak to Roblox FPS),
//!    while strictly leaving Alt/Win combinations (like Alt+F4) untouched.
//! 2. An explicit `hotkeys.passthrough` switch: either swallow bound keys so the game
//!    never receives them, or pass them through so both the game and Micro-Piano react.

use std::sync::Arc;

use tauri::{AppHandle, Emitter, Manager};

use crate::config::Config;
use crate::engine::Engine;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BindSpec {
    pub id: &'static str,
    pub vk: u16,
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub super_key: bool,
    /// `Some(true)` for NumpadEnter, `Some(false)` for main Enter, `None` otherwise.
    pub extended: Option<bool>,
}

/// (action id, shortcut string) for every bindable action.
fn binds(cfg: &Config) -> [(&'static str, String); 4] {
    [
        ("qwerty_pause", cfg.qwerty.hotkey.clone()),
        ("learn_pause", cfg.hotkeys.learn_pause.clone()),
        ("learn_slower", cfg.hotkeys.learn_slower.clone()),
        ("learn_faster", cfg.hotkeys.learn_faster.clone()),
    ]
}

/// Did any hotkey setting (key binding or passthrough mode) change between two configs?
pub fn changed(old: &Config, new: &Config) -> bool {
    old.hotkeys != new.hotkeys || old.qwerty.hotkey != new.qwerty.hotkey
}

/// Map a `KeyboardEvent.code` key name (as emitted by `src/lib/hotkey.ts`) to `(vk, extended)`.
fn key_to_vk(key: &str) -> Option<(u16, Option<bool>)> {
    // Function keys F1..F24 (VK_F1 = 0x70)
    if let Some(rest) = key.strip_prefix('F').or_else(|| key.strip_prefix('f')) {
        if let Ok(n) = rest.parse::<u16>() {
            if (1..=24).contains(&n) {
                return Some((0x6F + n, None));
            }
        }
    }
    // KeyA..KeyZ
    if let Some(rest) = key.strip_prefix("Key") {
        let b = rest.as_bytes();
        if b.len() == 1 && b[0].is_ascii_alphabetic() {
            return Some((b[0].to_ascii_uppercase() as u16, None));
        }
    }
    // Digit0..Digit9
    if let Some(rest) = key.strip_prefix("Digit") {
        let b = rest.as_bytes();
        if b.len() == 1 && b[0].is_ascii_digit() {
            return Some((b[0] as u16, None));
        }
    }
    // Numpad0..Numpad9 (VK_NUMPAD0 = 0x60)
    if let Some(rest) = key.strip_prefix("Numpad") {
        if rest.len() == 1 && rest.as_bytes()[0].is_ascii_digit() {
            return Some((0x60 + (rest.as_bytes()[0] - b'0') as u16, None));
        }
    }
    // Single ASCII letter or digit fallback
    if key.len() == 1 {
        let b = key.as_bytes()[0];
        if b.is_ascii_alphanumeric() {
            return Some((b.to_ascii_uppercase() as u16, None));
        }
    }
    let res = match key {
        "Space" => (0x20, None),
        "Enter" => (0x0D, Some(false)),
        "NumpadEnter" => (0x0D, Some(true)),
        "Tab" => (0x09, None),
        "Backspace" => (0x08, None),
        "Escape" => (0x1B, None),
        "Pause" => (0x13, None),
        "CapsLock" => (0x14, None),
        "NumLock" => (0x90, None),
        "ScrollLock" => (0x91, None),
        "PrintScreen" => (0x2C, None),
        "PageUp" => (0x21, None),
        "PageDown" => (0x22, None),
        "End" => (0x23, None),
        "Home" => (0x24, None),
        "ArrowLeft" => (0x25, None),
        "ArrowUp" => (0x26, None),
        "ArrowRight" => (0x27, None),
        "ArrowDown" => (0x28, None),
        "Insert" => (0x2D, None),
        "Delete" => (0x2E, None),
        "NumpadMultiply" => (0x6A, None),
        "NumpadAdd" => (0x6B, None),
        "NumpadSubtract" => (0x6D, None),
        "NumpadDecimal" => (0x6E, None),
        "NumpadDivide" => (0x6F, None),
        "Semicolon" => (0xBA, None),
        "Equal" => (0xBB, None),
        "Comma" => (0xBC, None),
        "Minus" => (0xBD, None),
        "Period" => (0xBE, None),
        "Slash" => (0xBF, None),
        "Backquote" => (0xC0, None),
        "BracketLeft" => (0xDB, None),
        "Backslash" => (0xDC, None),
        "BracketRight" => (0xDD, None),
        "Quote" => (0xDE, None),
        "AudioVolumeMute" | "VolumeMute" => (0xAD, None),
        "AudioVolumeDown" | "VolumeDown" => (0xAE, None),
        "AudioVolumeUp" | "VolumeUp" => (0xAF, None),
        "MediaTrackNext" => (0xB0, None),
        "MediaTrackPrevious" => (0xB1, None),
        "MediaStop" => (0xB2, None),
        "MediaPlayPause" => (0xB3, None),
        _ => return None,
    };
    Some(res)
}

/// Parse a shortcut string such as `"F5"`, `"Ctrl+Alt+KeyP"`, `"Shift+F4"` into a `BindSpec`.
pub fn parse_bind(id: &'static str, s: &str) -> Option<BindSpec> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return None;
    }
    let mut ctrl = false;
    let mut alt = false;
    let mut shift = false;
    let mut super_key = false;
    let mut key_part: Option<&str> = None;

    for raw in trimmed.split('+') {
        let part = raw.trim();
        if part.is_empty() {
            return None;
        }
        match part.to_ascii_lowercase().as_str() {
            "ctrl" | "control" => ctrl = true,
            "alt" => alt = true,
            "shift" => shift = true,
            "super" | "meta" | "win" | "cmd" => super_key = true,
            _ => {
                if key_part.is_some() {
                    return None;
                }
                key_part = Some(part);
            }
        }
    }
    let (vk, extended) = key_to_vk(key_part?)?;
    Some(BindSpec { id, vk, ctrl, alt, shift, super_key, extended })
}

/// Compile config binds into hook specs + any action IDs whose strings failed or collided.
pub fn compile(cfg: &Config) -> (Vec<BindSpec>, Vec<&'static str>) {
    let mut out: Vec<BindSpec> = Vec::new();
    let mut failed: Vec<&'static str> = Vec::new();
    for (id, s) in binds(cfg) {
        if s.trim().is_empty() {
            continue;
        }
        match parse_bind(id, &s) {
            Some(spec) => {
                let dup = out.iter().any(|x| {
                    x.vk == spec.vk
                        && x.ctrl == spec.ctrl
                        && x.alt == spec.alt
                        && x.shift == spec.shift
                        && x.super_key == spec.super_key
                        && x.extended == spec.extended
                });
                if dup {
                    failed.push(id);
                } else {
                    out.push(spec);
                }
            }
            None => failed.push(id),
        }
    }
    (out, failed)
}

/// Match a physical key press against active binds.
///
/// Pass 1 checks for an exact modifier match.
/// Pass 2 allows unmodified binds (e.g. `F3`/`F4`/`F5`/`F8`) to still fire when
/// physical Shift or Ctrl is held during piano playing, while never hijacking Alt/Win
/// shortcuts (like `Alt+F4`).
pub fn match_bind(binds: &[BindSpec], vk: u16, extended: bool, ctrl: bool, alt: bool, shift: bool, super_key: bool) -> Option<&'static str> {
    let key_ok = |b: &BindSpec| b.vk == vk && b.extended.map(|e| e == extended).unwrap_or(true);
    // Pass 1: exact modifier match
    for b in binds {
        if key_ok(b) && b.ctrl == ctrl && b.alt == alt && b.shift == shift && b.super_key == super_key {
            return Some(b.id);
        }
    }
    // Pass 2: unmodified binds tolerate Shift/Ctrl (black / 88-key notes), never Alt/Win
    if !alt && !super_key {
        for b in binds {
            if key_ok(b) && !b.ctrl && !b.alt && !b.shift && !b.super_key {
                return Some(b.id);
            }
        }
    }
    None
}

/// Push compiled binds + passthrough flag into the keyboard hook and report any bad binds.
pub fn apply(app: &AppHandle, cfg: &Config) {
    let (compiled, failed) = compile(cfg);
    if let Some(e) = app.try_state::<Arc<Engine>>() {
        e.set_hotkeys(compiled, cfg.hotkeys.passthrough);
    }
    let _ = app.emit("hotkey-errors", failed);
}

/// Temporarily suspend global hotkeys while Settings → Binds records a new shortcut.
pub fn suspend(app: &AppHandle, on: bool) {
    if let Some(e) = app.try_state::<Arc<Engine>>() {
        e.set_hotkeys_suspended(on);
    }
}

/// Dispatch a triggered hotkey action.
pub fn on_triggered(app: &AppHandle, engine: &Engine, id: &str) {
    if id == "qwerty_pause" {
        engine.toggle_game_hotkey();
    } else {
        // learning playback lives in the page
        let _ = app.emit("hotkey", id);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_bind_strings() {
        for s in [
            "F3",
            "F8",
            "Ctrl+Alt+KeyP",
            "Shift+F5",
            "Alt+Digit1",
            "Ctrl+Numpad5",
            "Ctrl+Space",
            "PageUp",
            "Insert",
            "ArrowUp",
            "Ctrl+Shift+Super+F12",
            "NumpadEnter",
            "Enter",
        ] {
            assert!(parse_bind("test", s).is_some(), "failed to parse {s}");
        }
        let p = parse_bind("a", "Ctrl+Alt+KeyP").unwrap();
        assert_eq!((p.vk, p.ctrl, p.alt, p.shift, p.super_key), (b'P' as u16, true, true, false, false));
        let ne = parse_bind("b", "NumpadEnter").unwrap();
        assert_eq!((ne.vk, ne.extended), (0x0D, Some(true)));
        let en = parse_bind("c", "Enter").unwrap();
        assert_eq!((en.vk, en.extended), (0x0D, Some(false)));
    }

    #[test]
    fn match_tolerates_shift_ctrl_for_plain_binds_but_preserves_alt_f4() {
        let cfg = Config::default(); // F3 pause, F4 slower, F5 faster, F8 qwerty_pause
        let (list, failed) = compile(&cfg);
        assert!(failed.is_empty());
        let vk_f4 = 0x73;
        let vk_f5 = 0x74;

        // Plain F5
        assert_eq!(match_bind(&list, vk_f5, false, false, false, false, false), Some("learn_faster"));
        // Shift+F5 (playing black key / auto-play Shift) still matches learn_faster!
        assert_eq!(match_bind(&list, vk_f5, false, false, false, true, false), Some("learn_faster"));
        // Ctrl+F5 (88-key note) still matches learn_faster!
        assert_eq!(match_bind(&list, vk_f5, false, true, false, false, false), Some("learn_faster"));
        // Alt+F4 MUST NOT match F4!
        assert_eq!(match_bind(&list, vk_f4, false, false, true, false, false), None);
        // Win+F4 MUST NOT match F4!
        assert_eq!(match_bind(&list, vk_f4, false, false, false, false, true), None);

        // Exact match takes priority if user explicitly binds Shift+F5 separately
        let custom = vec![
            parse_bind("learn_faster", "F5").unwrap(),
            parse_bind("learn_pause", "Shift+F5").unwrap(),
            parse_bind("qwerty_pause", "Ctrl+KeyP").unwrap(),
        ];
        assert_eq!(match_bind(&custom, vk_f5, false, false, false, true, false), Some("learn_pause"));
        assert_eq!(match_bind(&custom, vk_f5, false, false, false, false, false), Some("learn_faster"));
        // Modified bind Ctrl+P does NOT match plain P or Shift+P
        assert_eq!(match_bind(&custom, b'P' as u16, false, false, false, false, false), None);
        assert_eq!(match_bind(&custom, b'P' as u16, false, false, false, true, false), None);
        assert_eq!(match_bind(&custom, b'P' as u16, false, true, false, false, false), Some("qwerty_pause"));
    }
}
