//! Synthetic keyboard input via `SendInput`.

use std::mem::size_of;
use std::thread;
use std::time::{Duration, Instant};

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE,
    VIRTUAL_KEY, VK_BACK, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};

use super::INJECT_MARKER;

const VK_C: VIRTUAL_KEY = 0x43;
const VK_V: VIRTUAL_KEY = 0x56;
/// Gap between synthetic key presses, so slow apps (Electron) keep order.
const KEY_GAP: Duration = Duration::from_micros(1500);

fn key(vk: VIRTUAL_KEY, scan: u16, flags: u32) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: INJECT_MARKER },
        },
    }
}

fn send(inputs: &[INPUT]) {
    if inputs.is_empty() {
        return;
    }
    // SAFETY: the slice is valid for its length; cbSize is the struct size.
    unsafe { SendInput(inputs.len() as u32, inputs.as_ptr(), size_of::<INPUT>() as i32) };
    thread::sleep(KEY_GAP);
}

fn is_down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: trivial query.
    (unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000) != 0
}

/// Block until Ctrl/Alt/Shift/Win are all released (or `timeout`).
pub fn wait_for_modifiers_release(timeout: Duration) {
    let deadline = Instant::now() + timeout;
    while [VK_CONTROL, VK_MENU, VK_SHIFT, VK_LWIN, VK_RWIN].into_iter().any(is_down) {
        if Instant::now() >= deadline {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

pub fn send_backspaces(n: usize) {
    for _ in 0..n {
        send(&[key(VK_BACK, 0, 0), key(VK_BACK, 0, KEYEVENTF_KEYUP)]);
    }
}

/// Type text as Unicode key events (independent of the active layout).
pub fn type_text(text: &str) {
    let mut units = [0u16; 2];
    for c in text.chars() {
        // A non-BMP char is two UTF-16 units, sent as one batch.
        let mut batch = Vec::with_capacity(4);
        for &u in c.encode_utf16(&mut units).iter() {
            batch.push(key(0, u, KEYEVENTF_UNICODE));
        }
        for &u in c.encode_utf16(&mut units).iter() {
            batch.push(key(0, u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
        }
        send(&batch);
    }
}

fn ctrl_chord(vk: VIRTUAL_KEY) {
    send(&[key(VK_CONTROL, 0, 0), key(vk, 0, 0), key(vk, 0, KEYEVENTF_KEYUP), key(VK_CONTROL, 0, KEYEVENTF_KEYUP)]);
}

pub fn press_copy() {
    ctrl_chord(VK_C);
}

pub fn press_paste() {
    ctrl_chord(VK_V);
}
