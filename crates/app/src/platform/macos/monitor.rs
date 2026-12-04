//! Keyboard monitor: a *listen-only* Quartz event tap on its own thread.
//!
//! * Listen-only: we can never delay, drop or alter the user's input.
//! * Requires the Input Monitoring permission; while it is missing we poll
//!   every few seconds so granting it takes effect without a restart.
//! * Secure input (password fields) hides keystrokes from taps entirely.
//! * Our own synthetic events carry [`INJECT_MARKER`] and are ignored.

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use core_foundation::base::TCFType;
use core_foundation::mach_port::CFMachPortRef;
use core_foundation::runloop::{kCFRunLoopCommonModes, CFRunLoop};
use core_graphics::event::{
    CGEvent, CGEventFlags, CGEventTap, CGEventTapLocation, CGEventTapOptions, CGEventTapPlacement, CGEventType,
    CallbackResult, EventField,
};
use fixgibberish_core::{Change, KeyInput};
use foreign_types::ForeignType;

use super::ffi;
use crate::shared::{MonitorEvent, Shared};

/// Tag stored in `kCGEventSourceUserData` of every event we synthesise.
pub const INJECT_MARKER: i64 = 0x4C46_5846; // "LFXF"

type Notify = Arc<dyn Fn(MonitorEvent) + Send + Sync>;

/// The live tap's mach port, so the callback can re-enable it after macOS
/// disables it (timeout / user input).
static TAP_PORT: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

pub fn start_keyboard_monitor(shared: Arc<Shared>, notify: Notify) {
    let spawned = thread::Builder::new().name("lf-keymon".into()).spawn(move || loop {
        if !ffi::listen_access() {
            notify(MonitorEvent::Status { active: false });
            thread::sleep(Duration::from_secs(3));
            continue;
        }
        let (s, n) = (shared.clone(), notify.clone());
        let tap = CGEventTap::new(
            CGEventTapLocation::Session,
            CGEventTapPlacement::TailAppendEventTap,
            CGEventTapOptions::ListenOnly,
            vec![
                CGEventType::KeyDown,
                CGEventType::LeftMouseDown,
                CGEventType::RightMouseDown,
                CGEventType::OtherMouseDown,
            ],
            move |_proxy, etype, event| {
                on_event(&s, &n, etype, event);
                CallbackResult::Keep
            },
        );
        let Ok(tap) = tap else {
            notify(MonitorEvent::Status { active: false });
            thread::sleep(Duration::from_secs(3));
            continue;
        };
        let Ok(source) = tap.mach_port().create_runloop_source(0) else {
            thread::sleep(Duration::from_secs(3));
            continue;
        };
        TAP_PORT.store(tap.mach_port().as_concrete_TypeRef() as *mut c_void, Ordering::SeqCst);
        // SAFETY: kCFRunLoopCommonModes is an immutable CF constant.
        CFRunLoop::get_current().add_source(&source, unsafe { kCFRunLoopCommonModes });
        tap.enable();
        notify(MonitorEvent::Status { active: true });
        CFRunLoop::run_current(); // returns only if the tap's port dies
        TAP_PORT.store(ptr::null_mut(), Ordering::SeqCst);
        drop(tap);
        notify(MonitorEvent::Status { active: false });
        thread::sleep(Duration::from_secs(1));
    });
    if let Err(e) = spawned {
        eprintln!("FixGibberish: cannot start keyboard monitor: {e}");
    }
}

fn on_event(shared: &Shared, notify: &Notify, etype: CGEventType, event: &CGEvent) {
    match etype {
        CGEventType::TapDisabledByTimeout | CGEventType::TapDisabledByUserInput => {
            let port = TAP_PORT.load(Ordering::SeqCst);
            if !port.is_null() {
                // SAFETY: the port belongs to the live tap owned by our thread.
                unsafe { ffi::CGEventTapEnable(port as CFMachPortRef, true) };
            }
            // We may have missed keystrokes.
            report(notify, shared.reset());
        }
        CGEventType::KeyDown => {
            if event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == INJECT_MARKER {
                return;
            }
            let pid = event.get_integer_value_field(EventField::EVENT_TARGET_UNIX_PROCESS_ID) as i32;
            let key = classify(event);
            report(notify, shared.apply(key, pid));
        }
        CGEventType::LeftMouseDown | CGEventType::RightMouseDown | CGEventType::OtherMouseDown => {
            if event.get_integer_value_field(EventField::EVENT_SOURCE_USER_DATA) == INJECT_MARKER {
                return;
            }
            let p = event.location();
            if !shared.popup_contains(p.x, p.y) {
                report(notify, shared.reset());
            }
        }
        _ => {}
    }
}

fn report(notify: &Notify, change: Change) {
    match change {
        Change::Grew { word_boundary: true } => notify(MonitorEvent::Boundary),
        Change::Shrunk => notify(MonitorEvent::Shrunk),
        Change::Cleared => notify(MonitorEvent::Cleared),
        Change::Grew { word_boundary: false } | Change::Unchanged => {}
    }
}

/// Reduce a key-down event to its effect on the text before the caret.
fn classify(event: &CGEvent) -> KeyInput {
    let flags = event.get_flags();
    if flags.intersects(
        CGEventFlags::CGEventFlagCommand | CGEventFlags::CGEventFlagControl | CGEventFlags::CGEventFlagAlternate,
    ) {
        // Shortcuts (and ⌥-word-navigation/deletion) move the caret or change
        // text in ways we cannot track.
        return KeyInput::Reset;
    }
    let keycode = event.get_integer_value_field(EventField::KEYBOARD_EVENT_KEYCODE);
    match keycode {
        51 => return KeyInput::Backspace,
        // Return, keypad Enter, Tab, Esc, forward-delete, Home, End, PgUp,
        // PgDn, arrows.
        36 | 76 | 48 | 53 | 117 | 115 | 119 | 116 | 121 | 123..=126 => return KeyInput::Reset,
        _ => {}
    }
    let mut buf = [0u16; 8];
    let mut len: std::os::raw::c_ulong = 0;
    // SAFETY: valid event pointer; buffer length is passed correctly.
    unsafe {
        ffi::CGEventKeyboardGetUnicodeString(
            event.as_ptr() as *const c_void,
            buf.len() as _,
            &mut len,
            buf.as_mut_ptr(),
        )
    };
    let len = (len as usize).min(buf.len());
    let mut chars = char::decode_utf16(buf[..len].iter().copied());
    match (chars.next(), chars.next()) {
        // Function keys produce private-use characters.
        (Some(Ok(c)), None) if !c.is_control() && !('\u{F700}'..='\u{F8FF}').contains(&c) => KeyInput::Char(c),
        // Dead keys, multi-char output, undecodable: be conservative.
        _ => KeyInput::Reset,
    }
}
