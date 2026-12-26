//! Turns notes into keystrokes for the focused game window.

pub mod capture;
pub mod layout;

use crossbeam_channel::{Receiver, RecvTimeoutError, Sender};
use std::collections::HashMap;
use std::time::{Duration, Instant};

use crate::config::QwertyConfig;
use layout::KeyStroke;

pub enum KeyCmd {
    On(u8),
    /// Press and keep holding until `Off`, but at most this many ms (auto-play sustain).
    Hold(u8, u32),
    Off(u8),
    AllUp,
    Config(QwertyConfig),
    Enabled(bool),
}

#[derive(Clone, Debug, serde::Serialize)]
pub struct KeySent {
    pub note: u8,
    pub key_note: u8,
    pub label: String,
    pub on: bool,
}

/// Executable name of the foreground window's process, and whether it is us.
pub fn foreground() -> (String, bool) {
    platform::foreground()
}

pub fn target_ok(cfg: &QwertyConfig) -> (bool, String) {
    let (exe, ours) = foreground();
    if ours {
        return (false, exe);
    }
    if cfg.target_mode == "any" {
        return (!exe.is_empty(), exe);
    }
    let lower = exe.to_lowercase();
    let ok = cfg.targets.iter().any(|t| t.to_lowercase() == lower);
    (ok, exe)
}

pub fn spawn<F>(cfg: QwertyConfig, on_sent: F) -> Sender<KeyCmd>
where
    F: Fn(KeySent) + Send + 'static,
{
    let (tx, rx) = crossbeam_channel::unbounded();
    std::thread::Builder::new()
        .name("keys".into())
        .spawn(move || run(cfg, rx, on_sent))
        .expect("spawn key thread");
    tx
}

struct Active {
    key_note: u8,
    stroke: KeyStroke,
    /// pressed with `Hold`: released by `Off` (or its cap) even in tap mode
    held: bool,
    /// which press this is, so a stale timer never lifts a newer press of the same note
    press_id: u64,
}

fn run<F: Fn(KeySent)>(mut cfg: QwertyConfig, rx: Receiver<KeyCmd>, on_sent: F) {
    let mut table = layout::build(&cfg.layout);
    let mut enabled = cfg.enabled;
    // original note → what we pressed for it
    let mut active: HashMap<u8, Active> = HashMap::new();
    // virtual key → original note currently holding it down
    let mut vk_owner: HashMap<u16, u8> = HashMap::new();
    // timed releases: (when, note, press generation)
    let mut taps: Vec<(Instant, u8, u64)> = Vec::new();
    let mut press_id: u64 = 0;

    loop {
        let timeout = taps.iter().map(|t| t.0).min().map(|t| t.saturating_duration_since(Instant::now())).unwrap_or(Duration::from_millis(200));
        let first = match rx.recv_timeout(timeout) {
            Ok(c) => Some(c),
            Err(RecvTimeoutError::Timeout) => None,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        // Batch everything that arrived together (chords come within a millisecond).
        let mut batch: Vec<KeyCmd> = Vec::new();
        if let Some(c) = first {
            batch.push(c);
            std::thread::sleep(Duration::from_millis(1));
            while let Ok(c) = rx.try_recv() {
                batch.push(c);
            }
        }

        let mut releases: Vec<u8> = Vec::new();
        let mut presses: Vec<(u8, u8, KeyStroke, Option<u32>)> = Vec::new();
        let now = Instant::now();
        taps.retain(|(t, n, g)| {
            if *t <= now {
                if active.get(n).is_some_and(|a| a.press_id == *g) {
                    releases.push(*n);
                }
                false
            } else {
                true
            }
        });
        for cmd in batch {
            match cmd {
                KeyCmd::Config(c) => {
                    table = layout::build(&c.layout);
                    enabled = c.enabled;
                    cfg = c;
                }
                KeyCmd::Enabled(e) => {
                    enabled = e;
                    if !e {
                        releases.extend(active.keys().copied());
                    }
                }
                KeyCmd::AllUp => releases.extend(active.keys().copied()),
                KeyCmd::Off(n) => {
                    if cfg.press != "tap" || active.get(&n).is_some_and(|a| a.held) {
                        releases.push(n);
                    }
                }
                KeyCmd::On(n) | KeyCmd::Hold(n, _) => {
                    if !enabled {
                        continue;
                    }
                    if !target_ok(&cfg).0 {
                        continue;
                    }
                    let hold = match cmd {
                        KeyCmd::Hold(_, ms) => Some(ms),
                        _ => None,
                    };
                    let fold = cfg.out_of_range != "skip";
                    if let Some((kn, ks)) = layout::resolve(&table, n as i32 + cfg.transpose, fold) {
                        presses.push((n, kn, ks, hold));
                    }
                }
            }
        }

        // Releases first.
        let mut ups: Vec<u16> = Vec::new();
        for n in releases {
            if let Some(a) = active.remove(&n) {
                if vk_owner.get(&a.stroke.vk) == Some(&n) {
                    vk_owner.remove(&a.stroke.vk);
                    ups.push(a.stroke.vk);
                    on_sent(KeySent { note: n, key_note: a.key_note, label: a.stroke.label.clone(), on: false });
                }
            }
        }
        // A physical key already held for another note must be released before re-pressing.
        for (n, _, ks, _) in &presses {
            if let Some(prev) = vk_owner.remove(&ks.vk) {
                active.remove(&prev);
                ups.push(ks.vk);
            }
            if let Some(a) = active.remove(n) {
                if vk_owner.get(&a.stroke.vk) == Some(n) {
                    vk_owner.remove(&a.stroke.vk);
                    ups.push(a.stroke.vk);
                }
            }
        }
        ups.sort_unstable();
        ups.dedup();
        if !ups.is_empty() {
            platform::keys_up(&ups);
        }
        if presses.is_empty() {
            continue;
        }
        // Plain keys, then the Shift group, then the Ctrl group, so a modifier never
        // leaks onto a key that should be unmodified.
        let plain: Vec<u16> = presses.iter().filter(|p| !p.2.shift && !p.2.ctrl).map(|p| p.2.vk).collect();
        let shifted: Vec<u16> = presses.iter().filter(|p| p.2.shift).map(|p| p.2.vk).collect();
        let ctrl: Vec<u16> = presses.iter().filter(|p| p.2.ctrl).map(|p| p.2.vk).collect();
        if !plain.is_empty() {
            platform::keys_down(&plain, None);
        }
        if !shifted.is_empty() {
            platform::keys_down(&shifted, Some(platform::Modifier::Shift));
        }
        if !ctrl.is_empty() {
            platform::keys_down(&ctrl, Some(platform::Modifier::Ctrl));
        }
        let pressed_at = Instant::now();
        let tap_at = pressed_at + Duration::from_millis(cfg.tap_ms.max(10) as u64);
        for (n, kn, ks, hold) in presses {
            on_sent(KeySent { note: n, key_note: kn, label: ks.label.clone(), on: true });
            press_id += 1;
            vk_owner.insert(ks.vk, n);
            active.insert(n, Active { key_note: kn, stroke: ks, held: hold.is_some(), press_id });
            match hold {
                Some(ms) => taps.push((pressed_at + Duration::from_millis(ms.max(cfg.tap_ms.max(10)) as u64), n, press_id)),
                None if cfg.press == "tap" => taps.push((tap_at, n, press_id)),
                None => {}
            }
        }
    }
    let held: Vec<u16> = vk_owner.keys().copied().collect();
    if !held.is_empty() {
        platform::keys_up(&held);
    }
}

#[cfg(windows)]
mod platform {
    use std::time::Duration;
    use windows::core::PWSTR;
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

    #[derive(Clone, Copy)]
    pub enum Modifier {
        Shift,
        Ctrl,
    }

    const SCAN_LSHIFT: u16 = 0x2A;
    const SCAN_LCTRL: u16 = 0x1D;

    fn scan(vk: u16) -> u16 {
        unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) as u16 }
    }

    fn input(scan: u16, up: bool) -> INPUT {
        let mut flags = KEYEVENTF_SCANCODE;
        if up {
            flags |= KEYEVENTF_KEYUP;
        }
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(0), wScan: scan, dwFlags: flags | KEYBD_EVENT_FLAGS(0), time: 0, dwExtraInfo: 0 } },
        }
    }

    fn send(inputs: &[INPUT]) {
        if inputs.is_empty() {
            return;
        }
        unsafe {
            SendInput(inputs, std::mem::size_of::<INPUT>() as i32);
        }
    }

    pub fn keys_down(vks: &[u16], modifier: Option<Modifier>) {
        let m = modifier.map(|m| match m {
            Modifier::Shift => SCAN_LSHIFT,
            Modifier::Ctrl => SCAN_LCTRL,
        });
        if let Some(ms) = m {
            send(&[input(ms, false)]);
            // let the game register the modifier before the key
            std::thread::sleep(Duration::from_millis(4));
        }
        let downs: Vec<INPUT> = vks.iter().map(|vk| input(scan(*vk), false)).collect();
        send(&downs);
        if let Some(ms) = m {
            // keep the modifier down for at least one game frame
            std::thread::sleep(Duration::from_millis(18));
            send(&[input(ms, true)]);
        }
    }

    pub fn keys_up(vks: &[u16]) {
        let ups: Vec<INPUT> = vks.iter().map(|vk| input(scan(*vk), true)).collect();
        send(&ups);
    }

    pub fn foreground() -> (String, bool) {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return (String::new(), false);
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return (String::new(), false);
            }
            let ours = pid == std::process::id();
            let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return (String::new(), ours);
            };
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let name = if QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok() {
                let full = String::from_utf16_lossy(&buf[..len as usize]);
                full.rsplit(['\\', '/']).next().unwrap_or("").to_string()
            } else {
                String::new()
            };
            let _ = CloseHandle(h);
            (name, ours)
        }
    }
}

#[cfg(not(windows))]
mod platform {
    #[derive(Clone, Copy)]
    pub enum Modifier {
        Shift,
        Ctrl,
    }
    pub fn keys_down(_vks: &[u16], _m: Option<Modifier>) {}
    pub fn keys_up(_vks: &[u16]) {}
    pub fn foreground() -> (String, bool) {
        (String::new(), false)
    }
}
