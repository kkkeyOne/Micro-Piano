//! Low-level global keyboard hook (Windows `WH_KEYBOARD_LL`) serving two jobs:
//! 1. Passive PC-keyboard piano capture while playing directly inside Roblox
//!    (Learn + Keyboard + «Засчитывать в игре» + F8 active).
//! 2. Global hotkeys (`F3`/`F4`/`F5`/`F8` or custom binds) with an explicit
//!    `passthrough` mode: either swallow bound keys so the game never sees them
//!    (even while Shift/Ctrl is held during play), or let them pass through to
//!    the game while also triggering the Micro-Piano action.
//!
//! All injected (`SendInput`) events are ignored so auto-play never interferes.

use crossbeam_channel::{Receiver, Sender};
use parking_lot::RwLock;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::hotkeys::BindSpec;

#[derive(Clone, Copy, Debug)]
pub struct RawKey {
    pub down: bool,
    /// US QWERTY virtual-key code (`'0'..='9'` or `'A'..='Z'`), derived from hardware scan code.
    pub vk: u16,
    pub shift: bool,
    pub ctrl: bool,
}

pub enum CaptureMsg {
    Key(RawKey),
    ReleaseAll,
    Hotkey(&'static str),
}

pub struct CaptureHandle {
    /// True only while Learn + Keyboard + send_keys + qwerty.enabled are all on.
    active: Arc<AtomicBool>,
    /// True while at least one piano key pressed via the hook is still held down
    /// (so key-up always reaches the consumer even if capture was just toggled off).
    any_held: Arc<AtomicBool>,
    /// Compiled global hotkeys.
    binds: Arc<RwLock<Vec<BindSpec>>>,
    /// True = pass bound keys through to the active game/window; false = swallow them.
    passthrough: Arc<AtomicBool>,
    /// True while Settings → Binds is recording a new key.
    suspended: Arc<AtomicBool>,
    tx: Sender<CaptureMsg>,
}

impl CaptureHandle {
    pub fn set_active(&self, on: bool) {
        let prev = self.active.swap(on, Ordering::Relaxed);
        if prev && !on {
            let _ = self.tx.send(CaptureMsg::ReleaseAll);
        }
    }

    pub fn set_any_held(&self, held: bool) {
        self.any_held.store(held, Ordering::Relaxed);
    }

    pub fn set_hotkeys(&self, binds: Vec<BindSpec>, passthrough: bool) {
        *self.binds.write() = binds;
        self.passthrough.store(passthrough, Ordering::Relaxed);
    }

    pub fn set_suspended(&self, on: bool) {
        self.suspended.store(on, Ordering::Relaxed);
    }
}

pub fn spawn() -> (CaptureHandle, Receiver<CaptureMsg>) {
    let (tx, rx) = crossbeam_channel::unbounded();
    let active = Arc::new(AtomicBool::new(false));
    let any_held = Arc::new(AtomicBool::new(false));
    let binds = Arc::new(RwLock::new(Vec::new()));
    let passthrough = Arc::new(AtomicBool::new(false));
    let suspended = Arc::new(AtomicBool::new(false));
    platform::spawn_hook(tx.clone(), active.clone(), any_held.clone(), binds.clone(), passthrough.clone(), suspended.clone());
    (CaptureHandle { active, any_held, binds, passthrough, suspended, tx }, rx)
}

#[cfg(windows)]
mod platform {
    use super::{CaptureMsg, RawKey};
    use crate::hotkeys::{self, BindSpec};
    use crate::keys::layout::scan_to_vk;
    use crossbeam_channel::Sender;
    use parking_lot::RwLock;
    use std::cell::{Cell, RefCell};
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, OnceLock};
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        GetAsyncKeyState, VK_CONTROL, VK_LCONTROL, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RSHIFT, VK_RWIN, VK_SHIFT,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HC_ACTION,
        KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_INJECTED, LLKHF_LOWER_IL_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_SYSKEYDOWN, WM_SYSKEYUP,
    };

    struct HookState {
        tx: Sender<CaptureMsg>,
        active: Arc<AtomicBool>,
        any_held: Arc<AtomicBool>,
        binds: Arc<RwLock<Vec<BindSpec>>>,
        passthrough: Arc<AtomicBool>,
        suspended: Arc<AtomicBool>,
    }

    static HOOK_STATE: OnceLock<HookState> = OnceLock::new();

    // Physical modifier bitmask — updated ONLY from non-injected hook events on the
    // single Win32 hook thread, so synthetic Shift/Ctrl from auto-play's SendInput
    // never contaminates the user's real modifier state.
    const BIT_LSHIFT: u8 = 1 << 0;
    const BIT_RSHIFT: u8 = 1 << 1;
    const BIT_LCTRL: u8 = 1 << 2;
    const BIT_RCTRL: u8 = 1 << 3;

    thread_local! {
        static PHYS_MODS: Cell<u8> = const { Cell::new(0) };
        /// VK currently held down as a matched hotkey (prevents auto-repeat spam).
        static HOTKEY_DOWN: RefCell<[bool; 256]> = const { RefCell::new([false; 256]) };
        /// VK whose keydown was swallowed so its matching keyup is swallowed too.
        static SWALLOWED: RefCell<[bool; 256]> = const { RefCell::new([false; 256]) };
    }

    fn set_mod(bit: u8, down: bool) {
        PHYS_MODS.with(|m| {
            let cur = m.get();
            m.set(if down { cur | bit } else { cur & !bit });
        });
    }

    fn is_down(vk: u16) -> bool {
        unsafe { GetAsyncKeyState(vk as i32) < 0 }
    }

    /// Fast (<1 us) check whether Micro-Piano itself owns the active foreground window.
    /// Used so passthrough mode passes binds to external games, never into our own
    /// WebView2 window (where F5 would reload the UI and F3 would open Find).
    fn is_our_foreground() -> bool {
        unsafe {
            let hwnd = GetForegroundWindow();
            if hwnd.0.is_null() {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            pid != 0 && pid == std::process::id()
        }
    }

    unsafe extern "system" fn hook_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let kb = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
            // Skip synthetic / injected events (including our own SendInput auto-play).
            let injected = (kb.flags.0 & (LLKHF_INJECTED.0 | LLKHF_LOWER_IL_INJECTED.0)) != 0;
            if !injected {
                let msg = wparam.0 as u32;
                let down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
                let up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
                if down || up {
                    let vk = kb.vkCode as u16;
                    if vk == VK_LSHIFT.0 {
                        set_mod(BIT_LSHIFT, down);
                    } else if vk == VK_RSHIFT.0 {
                        set_mod(BIT_RSHIFT, down);
                    } else if vk == VK_SHIFT.0 {
                        set_mod(BIT_LSHIFT | BIT_RSHIFT, down);
                    } else if vk == VK_LCONTROL.0 {
                        set_mod(BIT_LCTRL, down);
                    } else if vk == VK_RCONTROL.0 {
                        set_mod(BIT_RCTRL, down);
                    } else if vk == VK_CONTROL.0 {
                        set_mod(BIT_LCTRL | BIT_RCTRL, down);
                    } else if let Some(st) = HOOK_STATE.get() {
                        let extended = (kb.flags.0 & LLKHF_EXTENDED.0) != 0;
                        let vk_idx = (vk as usize).min(255);

                        if up {
                            HOTKEY_DOWN.with(|h| h.borrow_mut()[vk_idx] = false);
                            let was_swallowed = SWALLOWED.with(|s| {
                                let mut arr = s.borrow_mut();
                                let prev = arr[vk_idx];
                                arr[vk_idx] = false;
                                prev
                            });
                            if was_swallowed {
                                return LRESULT(1);
                            }
                            if !extended {
                                if let Some(piano_vk) = scan_to_vk(kb.scanCode as u16) {
                                    if st.active.load(Ordering::Relaxed) || st.any_held.load(Ordering::Relaxed) {
                                        let _ = st.tx.send(CaptureMsg::Key(RawKey { down: false, vk: piano_vk, shift: false, ctrl: false }));
                                    }
                                }
                            }
                        } else {
                            // 1) Global hotkeys (unless recording a new bind in Settings → Binds)
                            if !st.suspended.load(Ordering::Relaxed) {
                                let already_down = HOTKEY_DOWN.with(|h| h.borrow()[vk_idx]);
                                if already_down {
                                    let swallow = SWALLOWED.with(|s| s.borrow()[vk_idx]);
                                    if swallow {
                                        return LRESULT(1);
                                    }
                                    return unsafe { CallNextHookEx(None, code, wparam, lparam) };
                                }
                                let mods = PHYS_MODS.with(|m| m.get());
                                let shift = (mods & (BIT_LSHIFT | BIT_RSHIFT)) != 0;
                                let ctrl = (mods & (BIT_LCTRL | BIT_RCTRL)) != 0;
                                let alt = is_down(VK_MENU.0);
                                let win = is_down(VK_LWIN.0) || is_down(VK_RWIN.0);

                                let matched = {
                                    let list = st.binds.read();
                                    hotkeys::match_bind(&list, vk, extended, ctrl, alt, shift, win)
                                };
                                if let Some(action_id) = matched {
                                    HOTKEY_DOWN.with(|h| h.borrow_mut()[vk_idx] = true);
                                    let _ = st.tx.send(CaptureMsg::Hotkey(action_id));
                                    if !st.passthrough.load(Ordering::Relaxed) || is_our_foreground() {
                                        SWALLOWED.with(|s| s.borrow_mut()[vk_idx] = true);
                                        return LRESULT(1);
                                    }
                                    return unsafe { CallNextHookEx(None, code, wparam, lparam) };
                                }
                            }

                            // 2) Passive PC-keyboard piano capture inside the game window
                            if !extended {
                                if let Some(piano_vk) = scan_to_vk(kb.scanCode as u16) {
                                    if st.active.load(Ordering::Relaxed)
                                        && !is_down(VK_MENU.0)
                                        && !is_down(VK_LWIN.0)
                                        && !is_down(VK_RWIN.0)
                                    {
                                        let mods = PHYS_MODS.with(|m| m.get());
                                        let shift = (mods & (BIT_LSHIFT | BIT_RSHIFT)) != 0;
                                        let ctrl = (mods & (BIT_LCTRL | BIT_RCTRL)) != 0;
                                        let _ = st.tx.send(CaptureMsg::Key(RawKey { down: true, vk: piano_vk, shift, ctrl }));
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        unsafe { CallNextHookEx(None, code, wparam, lparam) }
    }

    pub fn spawn_hook(
        tx: Sender<CaptureMsg>,
        active: Arc<AtomicBool>,
        any_held: Arc<AtomicBool>,
        binds: Arc<RwLock<Vec<BindSpec>>>,
        passthrough: Arc<AtomicBool>,
        suspended: Arc<AtomicBool>,
    ) {
        if HOOK_STATE.set(HookState { tx, active, any_held, binds, passthrough, suspended }).is_err() {
            return;
        }
        std::thread::Builder::new()
            .name("key-capture".into())
            .spawn(move || unsafe {
                let Ok(hook) = SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), None, 0) else {
                    eprintln!("[key-capture] SetWindowsHookExW failed");
                    return;
                };
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    let _ = TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
                let _ = UnhookWindowsHookEx(hook);
            })
            .ok();
    }
}

#[cfg(not(windows))]
mod platform {
    use super::CaptureMsg;
    use crate::hotkeys::BindSpec;
    use crossbeam_channel::Sender;
    use parking_lot::RwLock;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;
    pub fn spawn_hook(
        _tx: Sender<CaptureMsg>,
        _active: Arc<AtomicBool>,
        _any_held: Arc<AtomicBool>,
        _binds: Arc<RwLock<Vec<BindSpec>>>,
        _passthrough: Arc<AtomicBool>,
        _suspended: Arc<AtomicBool>,
    ) {
    }
}
