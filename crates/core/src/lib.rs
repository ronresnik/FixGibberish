//! Platform-independent core of FixGibberish: keyboard-layout (Hebrew, English, Russian)
//! conversion, wrong-layout detection and the bounded typing buffer.
//!
//! This crate has no dependencies, performs no I/O and contains no
//! platform code, so it is fully unit-testable.

#![forbid(unsafe_op_in_unsafe_fn)]

pub mod buffer;
pub mod detect;
pub mod layout;

pub use buffer::{Change, KeyInput, Run, TypingBuffer};
pub use detect::{Assessment, Detector, Verdict};
pub use layout::{convert, convert_char, dominant_layout, script_of, Layout, Pair, Profiles};
