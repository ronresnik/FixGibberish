//! macOS backend: Quartz event tap, CGEvent injection, NSPasteboard, Text
//! Input Sources, Accessibility caret lookup, SMAppService, NSPanel popup.

pub mod clipboard;
mod ffi;
mod inject;
mod input_source;
mod monitor;
mod popup;
mod system;

pub use inject::{press_copy, press_paste, send_backspaces, type_text, wait_for_modifiers_release};
pub use input_source::select_layout;
pub use monitor::start_keyboard_monitor;
pub use popup::Popup;
pub use system::*;
