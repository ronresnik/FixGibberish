//! Synthetic keyboard input (needs the Accessibility permission).

use std::thread;
use std::time::{Duration, Instant};

use core_graphics::event::{CGEvent, CGEventFlags, CGEventTapLocation, CGKeyCode, EventField};
use core_graphics::event_source::{CGEventSource, CGEventSourceStateID};

use super::ffi;
use super::monitor::INJECT_MARKER;

const KEY_A: CGKeyCode = 0;
const KEY_C: CGKeyCode = 8;
const KEY_V: CGKeyCode = 9;
const KEY_DELETE: CGKeyCode = 51;
/// Gap between synthetic key presses, so slow apps (Electron) keep order.
const KEY_GAP: Duration = Duration::from_micros(1500);

fn source() -> Option<CGEventSource> {
    // A private state source: physically held keys don't leak into our events.
    CGEventSource::new(CGEventSourceStateID::Private).ok()
}

fn post(src: &CGEventSource, key: CGKeyCode, down: bool, flags: CGEventFlags, text: Option<&str>) {
    let Ok(e) = CGEvent::new_keyboard_event(src.clone(), key, down) else {
        return;
    };
    e.set_flags(flags);
    if let Some(t) = text {
        e.set_string(t);
    }
    e.set_integer_value_field(EventField::EVENT_SOURCE_USER_DATA, INJECT_MARKER);
    e.post(CGEventTapLocation::HID);
}

fn tap(src: &CGEventSource, key: CGKeyCode, flags: CGEventFlags, text: Option<&str>) {
    post(src, key, true, flags, text);
    post(src, key, false, flags, text);
    thread::sleep(KEY_GAP);
}

/// Block until ⌘⌃⌥⇧ are all released (or `timeout`).
pub fn wait_for_modifiers_release(timeout: Duration) {
    let mask = (CGEventFlags::CGEventFlagCommand
        | CGEventFlags::CGEventFlagControl
        | CGEventFlags::CGEventFlagAlternate
        | CGEventFlags::CGEventFlagShift)
        .bits();
    let start = Instant::now();
    // SAFETY: plain query of global modifier state.
    while unsafe { ffi::CGEventSourceFlagsState(ffi::HID_SYSTEM_STATE) } & mask != 0 {
        if start.elapsed() >= timeout {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

pub fn send_backspaces(n: usize) {
    let Some(src) = source() else { return };
    for _ in 0..n {
        tap(&src, KEY_DELETE, CGEventFlags::empty(), None);
    }
}

/// Type `text` as Unicode key events (independent of the active layout).
pub fn type_text(text: &str) {
    let Some(src) = source() else { return };
    let mut buf = [0u8; 4];
    for c in text.chars() {
        tap(&src, KEY_A, CGEventFlags::empty(), Some(c.encode_utf8(&mut buf)));
    }
}

pub fn press_copy() {
    if let Some(src) = source() {
        tap(&src, KEY_C, CGEventFlags::CGEventFlagCommand, None);
    }
}

pub fn press_paste() {
    if let Some(src) = source() {
        tap(&src, KEY_V, CGEventFlags::CGEventFlagCommand, None);
    }
}
