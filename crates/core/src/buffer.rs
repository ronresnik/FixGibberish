//! A bounded, in-memory record of what the user typed since the caret last
//! moved, used to fix the most recent text without touching the clipboard.
//!
//! Privacy: this is the only place keystrokes are held. It is bounded, never
//! persisted or logged, and wiped (volatile zero writes) when cleared/dropped.

use crate::layout::{convert, script_of, Layout};

#[cfg(test)]
use crate::layout::Profiles;

/// A keystroke, already reduced to what it did to the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyInput {
    /// A printable character was inserted at the caret.
    Char(char),
    /// One character before the caret was deleted.
    Backspace,
    /// The caret moved / focus changed / a shortcut was used: we no longer
    /// know what surrounds the caret.
    Reset,
}

/// What a key did to the buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// A character was appended; `word_boundary` is true for whitespace.
    Grew {
        word_boundary: bool,
    },
    Shrunk,
    Cleared,
    Unchanged,
}

/// The trailing span of the buffer that looks like it was typed in the wrong
/// layout, with its conversion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    /// Number of characters to delete (backspaces) to remove `original`.
    pub len: usize,
    pub original: String,
    pub converted: String,
    pub from: Layout,
    pub to: Layout,
}

#[derive(Debug)]
pub struct TypingBuffer {
    chars: Vec<char>,
    max: usize,
}

impl TypingBuffer {
    pub const DEFAULT_MAX: usize = 512;

    pub fn new(max: usize) -> Self {
        let max = max.max(16);
        Self { chars: Vec::with_capacity(max), max }
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    pub fn apply(&mut self, key: KeyInput) -> Change {
        match key {
            KeyInput::Char(c) if c.is_control() => self.reset_change(),
            KeyInput::Char(c) => {
                if self.chars.len() >= self.max {
                    // Never grow unbounded; an extremely long run without any
                    // caret movement is not something we can safely fix anyway.
                    self.clear();
                }
                self.chars.push(c);
                Change::Grew { word_boundary: c.is_whitespace() }
            }
            KeyInput::Backspace => match self.chars.pop() {
                Some(_) => {
                    // Wipe the slot that just fell out of `len`.
                    self.wipe_spare();
                    Change::Shrunk
                }
                None => Change::Unchanged,
            },
            KeyInput::Reset => self.reset_change(),
        }
    }

    fn reset_change(&mut self) -> Change {
        if self.chars.is_empty() {
            Change::Unchanged
        } else {
            self.clear();
            Change::Cleared
        }
    }

    /// Wipe and empty the buffer.
    pub fn clear(&mut self) {
        let len = self.chars.len();
        self.chars.clear();
        // SAFETY: `len <= capacity`; the slots were initialised chars and
        // `char` has no drop glue, so writing '\0' over them is sound.
        unsafe { wipe(self.chars.as_mut_ptr(), len) };
    }

    fn wipe_spare(&mut self) {
        let len = self.chars.len();
        // SAFETY: the slot at `len` was initialised before the pop and is
        // within capacity.
        unsafe { wipe(self.chars.as_mut_ptr().add(len), 1) };
    }

    /// Replace the last `n` characters with `text` (used after we fix a run,
    /// so a second press of the hotkey flips it back).
    pub fn replace_tail(&mut self, n: usize, text: &str) {
        let keep = self.chars.len().saturating_sub(n);
        let old_len = self.chars.len();
        self.chars.truncate(keep);
        // SAFETY: slots keep..old_len were initialised and within capacity.
        unsafe { wipe(self.chars.as_mut_ptr().add(keep), old_len - keep) };
        for c in text.chars() {
            if self.chars.len() >= self.max {
                self.clear();
            }
            self.chars.push(c);
        }
    }

    pub fn text(&self) -> String {
        self.chars.iter().collect()
    }

    /// The trailing run of words that share the script of the last letter
    /// typed, stopping at the first word that contains a letter of another
    /// script (that part was typed correctly). Trailing whitespace is kept so
    /// the caret ends up where it was.
    ///
    /// `choose_target(text, from)` picks the layout the run was meant for
    /// (see [`Detector::choose_target`](crate::Detector::choose_target));
    /// returning `None` means there is nothing to convert to.
    pub fn fix_run(&self, choose_target: impl FnOnce(&str, Layout) -> Option<Layout>) -> Option<Run> {
        let chars = &self.chars;
        let from = chars.iter().rev().find_map(|&c| script_of(c))?;

        let end = chars.len();
        let mut start = end;
        let mut i = end;
        loop {
            while i > 0 && chars[i - 1].is_whitespace() {
                i -= 1;
            }
            if i == 0 {
                break;
            }
            let word_end = i;
            while i > 0 && !chars[i - 1].is_whitespace() {
                i -= 1;
            }
            if chars[i..word_end].iter().any(|&c| script_of(c).is_some_and(|l| l != from)) {
                break;
            }
            start = i;
        }
        if start == end {
            return None;
        }
        let original: String = chars[start..end].iter().collect();
        let to = choose_target(&original, from)?;
        let converted = convert(&original, from, to);
        Some(Run { len: end - start, original, converted, from, to })
    }
}

impl Default for TypingBuffer {
    fn default() -> Self {
        Self::new(Self::DEFAULT_MAX)
    }
}

impl Drop for TypingBuffer {
    fn drop(&mut self) {
        self.clear();
    }
}

/// Overwrite `n` chars at `p` with NUL using volatile writes so the optimiser
/// cannot elide them.
unsafe fn wipe(p: *mut char, n: usize) {
    for k in 0..n {
        // SAFETY: caller guarantees `p..p+n` is valid for writes.
        unsafe { std::ptr::write_volatile(p.add(k), '\0') };
    }
    std::sync::atomic::compiler_fence(std::sync::atomic::Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn he(_: &str, from: Layout) -> Option<Layout> {
        Profiles::default().targets(from).next()
    }

    fn typed(s: &str) -> TypingBuffer {
        let mut b = TypingBuffer::default();
        for c in s.chars() {
            b.apply(KeyInput::Char(c));
        }
        b
    }

    #[test]
    fn whole_wrong_sentence() {
        let b = typed("tbh fu,c ");
        let r = b.fix_run(he).unwrap();
        assert_eq!(r.original, "tbh fu,c ");
        assert_eq!(r.converted, "אני כותב ");
        assert_eq!(r.len, 9);
        assert_eq!((r.from, r.to), (Layout::English, Layout::Hebrew));
    }

    #[test]
    fn stops_at_correctly_typed_words() {
        let b = typed("שלום לכולם tbh fu,c");
        let r = b.fix_run(he).unwrap();
        assert_eq!(r.original, "tbh fu,c");
        assert_eq!(r.converted, "אני כותב");
    }

    #[test]
    fn backspace_and_reset() {
        let mut b = typed("abc");
        assert_eq!(b.apply(KeyInput::Backspace), Change::Shrunk);
        assert_eq!(b.text(), "ab");
        assert_eq!(b.apply(KeyInput::Reset), Change::Cleared);
        assert!(b.is_empty());
        assert_eq!(b.apply(KeyInput::Backspace), Change::Unchanged);
        assert_eq!(b.fix_run(he), None);
    }

    #[test]
    fn control_chars_reset() {
        let mut b = typed("abc");
        assert_eq!(b.apply(KeyInput::Char('\r')), Change::Cleared);
    }

    #[test]
    fn bounded() {
        let mut b = TypingBuffer::new(16);
        for _ in 0..1000 {
            b.apply(KeyInput::Char('a'));
            assert!(b.len() <= 16);
        }
    }

    #[test]
    fn replace_tail() {
        let mut b = typed("123 tbh");
        let r = b.fix_run(he).unwrap();
        assert_eq!(r.original, "123 tbh");
        b.replace_tail(3, "אני");
        assert_eq!(b.text(), "123 אני");
        b.replace_tail(100, "z");
        assert_eq!(b.text(), "z");
    }

    #[test]
    fn no_letters_no_run() {
        assert_eq!(typed("123 !! ").fix_run(he), None);
    }
}
