//! Keyboard monitor: `WH_KEYBOARD_LL` + `WH_MOUSE_LL` hooks on their own
//! thread.
//!
//! * The hooks only observe: they always call `CallNextHookEx` and never
//!   swallow or alter input.
//! * The callbacks do a few microseconds of work (a mutex and a buffer push),
//!   far below the system's low-level-hook timeout.
//! * Our own synthetic events carry [`INJECT_MARKER`] and are ignored.
//! * Elevated windows' input is invisible to a non-elevated process (UIPI),
//!   which is the safe default.

use std::ptr;
use std::sync::{Arc, OnceLock};
use std::thread;

use gibberishfix_core::{Change, KeyInput};
use windows_sys::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyState, GetKeyboardLayout, ToUnicodeEx, VIRTUAL_KEY, VK_APPS, VK_BACK, VK_CAPITAL,
    VK_CONTROL, VK_DELETE, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT,
    VK_LWIN, VK_MENU, VK_NEXT, VK_NUMLOCK, VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN,
    VK_SCROLL, VK_SHIFT, VK_TAB, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
    KBDLLHOOKSTRUCT, MSG, MSLLHOOKSTRUCT, WH_KEYBOARD_LL, WH_MOUSE_LL, WM_KEYDOWN, WM_LBUTTONDOWN, WM_MBUTTONDOWN,
    WM_NCLBUTTONDOWN, WM_RBUTTONDOWN, WM_SYSKEYDOWN, WM_XBUTTONDOWN,
};

use super::util::foreground;
use super::INJECT_MARKER;
use crate::shared::{MonitorEvent, Shared};

type Notify = Arc<dyn Fn(MonitorEvent) + Send + Sync>;

/// Hook procedures have no user-data pointer, so their context lives here.
static CTX: OnceLock<(Arc<Shared>, Notify)> = OnceLock::new();

pub fn start_keyboard_monitor(shared: Arc<Shared>, notify: Notify) {
    if CTX.set((shared, notify.clone())).is_err() {
        return; // already running
    }
    let spawned = thread::Builder::new().name("lf-keymon".into()).spawn(move || {
        // SAFETY: hooks are installed and removed on this thread, which runs
        // the message loop they need.
        unsafe {
            let kb = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), ptr::null_mut(), 0);
            let mouse = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), ptr::null_mut(), 0);
            notify(MonitorEvent::Status { active: !kb.is_null() });
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            if !kb.is_null() {
                UnhookWindowsHookEx(kb);
            }
            if !mouse.is_null() {
                UnhookWindowsHookEx(mouse);
            }
        }
        notify(MonitorEvent::Status { active: false });
    });
    if let Err(e) = spawned {
        eprintln!("GibberishFix: cannot start keyboard monitor: {e}");
    }
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && (wparam as u32 == WM_KEYDOWN || wparam as u32 == WM_SYSKEYDOWN) {
        // SAFETY: for WH_KEYBOARD_LL, lparam points to a KBDLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if info.dwExtraInfo != INJECT_MARKER {
            if let Some((shared, notify)) = CTX.get() {
                let fg = foreground();
                if let Some(key) = classify(info.vkCode as VIRTUAL_KEY, info.scanCode, fg.map(|f| f.1)) {
                    let pid = fg.map(|f| f.2 as i32).unwrap_or(0);
                    report(notify, shared.apply(key, pid));
                }
            }
        }
    }
    // SAFETY: always pass the event on.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

unsafe extern "system" fn mouse_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let msg = wparam as u32;
    let is_down = matches!(msg, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_NCLBUTTONDOWN);
    if code >= 0 && is_down {
        // SAFETY: for WH_MOUSE_LL, lparam points to an MSLLHOOKSTRUCT.
        let info = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        if info.dwExtraInfo != INJECT_MARKER {
            if let Some((shared, notify)) = CTX.get() {
                if !shared.popup_contains(info.pt.x as f64, info.pt.y as f64) {
                    report(notify, shared.reset());
                }
            }
        }
    }
    // SAFETY: always pass the event on.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

fn report(notify: &Notify, change: Change) {
    match change {
        Change::Grew { word_boundary: true } => notify(MonitorEvent::Boundary),
        Change::Shrunk => notify(MonitorEvent::Shrunk),
        Change::Cleared => notify(MonitorEvent::Cleared),
        Change::Grew { word_boundary: false } | Change::Unchanged => {}
    }
}

fn down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: trivial query.
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

/// Reduce a key-down to its effect on the text before the caret; `None` for
/// keys that don't affect it (modifiers, lock keys).
fn classify(vk: VIRTUAL_KEY, scan: u32, fg_thread: Option<u32>) -> Option<KeyInput> {
    match vk {
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_MENU | VK_LMENU | VK_RMENU
        | VK_LWIN | VK_RWIN | VK_CAPITAL | VK_NUMLOCK | VK_SCROLL => return None,
        VK_BACK => return Some(KeyInput::Backspace),
        VK_RETURN | VK_TAB | VK_ESCAPE | VK_DELETE | VK_INSERT | VK_HOME | VK_END | VK_PRIOR | VK_NEXT | VK_LEFT
        | VK_RIGHT | VK_UP | VK_DOWN | VK_APPS => return Some(KeyInput::Reset),
        _ => {}
    }
    // Shortcuts (Ctrl+…, Alt+…, Win+…) change text or the caret in ways we
    // cannot track. (AltGr = Ctrl+Alt is not used by the Hebrew/US layouts.)
    if down(VK_CONTROL) || down(VK_MENU) || down(VK_LWIN) || down(VK_RWIN) {
        return Some(KeyInput::Reset);
    }

    // Translate with the *foreground* thread's layout. We build the key
    // state ourselves: in a low-level hook GetKeyboardState is stale.
    let mut state = [0u8; 256];
    if down(VK_SHIFT) {
        state[VK_SHIFT as usize] = 0x80;
    }
    // SAFETY: trivial query.
    if unsafe { GetKeyState(VK_CAPITAL as i32) } & 1 != 0 {
        state[VK_CAPITAL as usize] = 0x01;
    }
    let mut buf = [0u16; 8];
    // SAFETY: valid buffers; flag 0x4 = do not change the keyboard state, so
    // dead keys typed by the user are not consumed (Windows 10 1607+).
    let n = unsafe {
        let hkl = GetKeyboardLayout(fg_thread.unwrap_or(0));
        ToUnicodeEx(vk as u32, scan, state.as_ptr(), buf.as_mut_ptr(), buf.len() as i32, 0x4, hkl)
    };
    if n != 1 {
        // Dead key (<0), no character (0) or several: be conservative.
        return Some(KeyInput::Reset);
    }
    match char::from_u32(buf[0] as u32) {
        Some(c) if !c.is_control() => Some(KeyInput::Char(c)),
        _ => Some(KeyInput::Reset),
    }
}
