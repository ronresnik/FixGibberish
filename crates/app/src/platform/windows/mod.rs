//! Windows backend: low-level keyboard/mouse hooks, SendInput, the Win32
//! clipboard, keyboard-layout switching, a GDI popup, the HKCU Run key and a
//! message-only window for commands from scripts / the `fixgibberish://` URL.

pub mod clipboard;
mod inject;
mod input_source;
mod monitor;
mod popup;
mod system;
mod util;

pub use inject::{press_copy, press_paste, send_backspaces, type_text, wait_for_modifiers_release};
pub use input_source::select_layout;
pub use monitor::start_keyboard_monitor;
pub use popup::Popup;
pub use system::*;

/// Tag stored in `dwExtraInfo` of every input event we synthesise, so our own
/// hook ignores it.
pub const INJECT_MARKER: usize = 0x4C46_5846; // "LFXF"
