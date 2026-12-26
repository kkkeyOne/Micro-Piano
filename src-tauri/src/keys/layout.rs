//! MIDI note → computer key mapping for Roblox-style virtual pianos.

use serde::Serialize;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
pub struct KeyStroke {
    /// Windows virtual-key code of the base key ('1'..'9', 'A'..'Z').
    pub vk: u16,
    pub shift: bool,
    pub ctrl: bool,
    /// Text shown in the UI, e.g. "t", "T", "Ctrl+1".
    pub label: String,
}

/// The classic 61-key layout (C2..C7) used by Roblox pianos and Virtual Piano.
const LAYOUT61: &str = "1!2@34$5%6^78*9(0qQwWeErtTyYuiIoOpPasSdDfgGhHjJklLzZxcCvVbBnm";
/// Extra keys of the 88-key layout, played with Ctrl.
const LOW15: &str = "1234567890qwert"; // A0..B1
const HIGH12: &str = "yuiopasdfghj"; // C#7..C8

fn vk_of(c: char) -> u16 {
    let c = c.to_ascii_uppercase();
    c as u16 // '0'-'9' and 'A'-'Z' map 1:1 to virtual-key codes
}

fn stroke61(c: char) -> KeyStroke {
    let shifted_digit = match c {
        '!' => Some('1'),
        '@' => Some('2'),
        '#' => Some('3'),
        '$' => Some('4'),
        '%' => Some('5'),
        '^' => Some('6'),
        '&' => Some('7'),
        '*' => Some('8'),
        '(' => Some('9'),
        ')' => Some('0'),
        _ => None,
    };
    if let Some(d) = shifted_digit {
        return KeyStroke { vk: vk_of(d), shift: true, ctrl: false, label: c.to_string() };
    }
    let shift = c.is_ascii_uppercase();
    KeyStroke { vk: vk_of(c), shift, ctrl: false, label: c.to_string() }
}

/// Full table indexed by MIDI note (0..128).
pub fn build(layout: &str) -> Vec<Option<KeyStroke>> {
    let mut t: Vec<Option<KeyStroke>> = vec![None; 128];
    for (i, c) in LAYOUT61.chars().enumerate() {
        t[36 + i] = Some(stroke61(c));
    }
    if layout == "roblox88" {
        for (i, c) in LOW15.chars().enumerate() {
            t[21 + i] = Some(KeyStroke { vk: vk_of(c), shift: false, ctrl: true, label: format!("Ctrl+{c}") });
        }
        for (i, c) in HIGH12.chars().enumerate() {
            t[97 + i] = Some(KeyStroke { vk: vk_of(c), shift: false, ctrl: true, label: format!("Ctrl+{c}") });
        }
    }
    t
}

pub fn range(table: &[Option<KeyStroke>]) -> (u8, u8) {
    let lo = table.iter().position(|k| k.is_some()).unwrap_or(36) as u8;
    let hi = table.iter().rposition(|k| k.is_some()).unwrap_or(96) as u8;
    (lo, hi)
}

/// Map a note into the layout, folding by octaves if requested.
pub fn resolve(table: &[Option<KeyStroke>], note: i32, fold: bool) -> Option<(u8, KeyStroke)> {
    let (lo, hi) = range(table);
    let mut n = note;
    if fold {
        while n < lo as i32 {
            n += 12;
        }
        while n > hi as i32 {
            n -= 12;
        }
    }
    if n < 0 || n > 127 {
        return None;
    }
    table[n as usize].clone().map(|k| (n as u8, k))
}

/// Labels for every note (for showing letters on falling notes / the keyboard).
pub fn labels(layout: &str) -> Vec<Option<String>> {
    build(layout).into_iter().map(|k| k.map(|k| k.label)).collect()
}

/// Fast O(1) reverse lookup: (physical US VK, shift, ctrl) → MIDI note.
/// Built directly from `build(layout)` so forward and reverse tables never drift.
#[derive(Clone, Debug)]
pub struct ReverseLayout {
    plain: [Option<u8>; 128],
    shift: [Option<u8>; 128],
    ctrl: [Option<u8>; 128],
}

impl ReverseLayout {
    pub fn new(layout: &str) -> Self {
        let mut r = ReverseLayout { plain: [None; 128], shift: [None; 128], ctrl: [None; 128] };
        for (note, entry) in build(layout).into_iter().enumerate() {
            let Some(k) = entry else { continue };
            let vk = k.vk as usize;
            if vk >= 128 {
                continue;
            }
            if k.ctrl {
                r.ctrl[vk] = Some(note as u8);
            } else if k.shift {
                r.shift[vk] = Some(note as u8);
            } else {
                r.plain[vk] = Some(note as u8);
            }
        }
        r
    }

    pub fn lookup(&self, vk: u16, shift: bool, ctrl: bool) -> Option<u8> {
        if vk >= 128 || (shift && ctrl) {
            return None;
        }
        let i = vk as usize;
        if ctrl {
            self.ctrl[i]
        } else if shift {
            self.shift[i]
        } else {
            self.plain[i]
        }
    }
}

/// Map a standard non-extended PS/2 Set 1 hardware scan code to its US QWERTY
/// virtual-key code (`'0'..='9'` or `'A'..='Z'`). Independent of OS keyboard layout
/// (Russian, English, etc.) and CapsLock, and excludes Numpad keys.
pub fn scan_to_vk(scan: u16) -> Option<u16> {
    let ch = match scan {
        0x02 => b'1',
        0x03 => b'2',
        0x04 => b'3',
        0x05 => b'4',
        0x06 => b'5',
        0x07 => b'6',
        0x08 => b'7',
        0x09 => b'8',
        0x0A => b'9',
        0x0B => b'0',
        0x10 => b'Q',
        0x11 => b'W',
        0x12 => b'E',
        0x13 => b'R',
        0x14 => b'T',
        0x15 => b'Y',
        0x16 => b'U',
        0x17 => b'I',
        0x18 => b'O',
        0x19 => b'P',
        0x1E => b'A',
        0x1F => b'S',
        0x20 => b'D',
        0x21 => b'F',
        0x22 => b'G',
        0x23 => b'H',
        0x24 => b'J',
        0x25 => b'K',
        0x26 => b'L',
        0x2C => b'Z',
        0x2D => b'X',
        0x2E => b'C',
        0x2F => b'V',
        0x30 => b'B',
        0x31 => b'N',
        0x32 => b'M',
        _ => return None,
    };
    Some(ch as u16)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roblox61_mapping() {
        let t = build("roblox61");
        assert_eq!(range(&t), (36, 96));
        let k = |n: usize| t[n].clone().unwrap();
        assert_eq!((k(36).vk, k(36).shift), ('1' as u16, false)); // C2
        assert_eq!((k(37).vk, k(37).shift), ('1' as u16, true)); // C#2 = '!'
        assert_eq!((k(60).vk, k(60).shift, k(60).label.as_str()), ('T' as u16, false, "t")); // C4
        assert_eq!((k(61).vk, k(61).shift, k(61).label.as_str()), ('T' as u16, true, "T")); // C#4
        assert_eq!(k(96).label, "m"); // C7
        assert!(t[35].is_none() && t[97].is_none());
    }

    #[test]
    fn roblox88_and_fold() {
        let t = build("roblox88");
        assert_eq!(range(&t), (21, 108));
        assert_eq!(t[21].clone().unwrap().label, "Ctrl+1");
        assert_eq!(t[108].clone().unwrap().label, "Ctrl+j");
        let t61 = build("roblox61");
        let (n, k) = resolve(&t61, 24, true).unwrap(); // C1 folds up to C2
        assert_eq!((n, k.label.as_str()), (36, "1"));
        assert!(resolve(&t61, 24, false).is_none());
        let (n, _) = resolve(&t61, 110, true).unwrap();
        assert!(n <= 96);
    }

    #[test]
    fn reverse_roundtrip_and_shift_black_keys() {
        for name in ["roblox61", "roblox88"] {
            let fwd = build(name);
            let rev = ReverseLayout::new(name);
            for (note, ks) in fwd.iter().enumerate() {
                if let Some(k) = ks {
                    assert_eq!(rev.lookup(k.vk, k.shift, k.ctrl), Some(note as u8), "{name} note {note}");
                }
            }
        }
        let r61 = ReverseLayout::new("roblox61");
        assert_eq!(r61.lookup(b'P' as u16, false, false), Some(69)); // A4 = p
        assert_eq!(r61.lookup(b'P' as u16, true, false), Some(70)); // A#4 = Shift+p
        assert_eq!(r61.lookup(b'6' as u16, true, false), Some(46)); // A#2 = Shift+6 (^)
        assert_eq!(r61.lookup(b'3' as u16, true, false), None); // no black key above E2
        assert_eq!(r61.lookup(b'1' as u16, false, true), None); // no Ctrl keys in 61-key
        let r88 = ReverseLayout::new("roblox88");
        assert_eq!(r88.lookup(b'1' as u16, false, true), Some(21)); // A0 = Ctrl+1
        assert_eq!(r88.lookup(b'J' as u16, false, true), Some(108)); // C8 = Ctrl+j
        assert_eq!(scan_to_vk(0x19), Some(b'P' as u16));
        assert_eq!(scan_to_vk(0x07), Some(b'6' as u16));
        assert_eq!(scan_to_vk(0x47), None); // Numpad 7 ignored
    }
}
