//! State shared between the keyboard-monitor thread and the UI thread.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use gibberishfix_core::{Change, KeyInput, TypingBuffer};

/// A rectangle in global screen coordinates (points, origin top-left of the
/// primary display — the coordinate space of input events).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Rect {
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

/// What the keyboard monitor tells the UI thread. Never carries text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonitorEvent {
    /// A word boundary (space) was typed.
    Boundary,
    /// A character was deleted.
    Shrunk,
    /// The buffer was cleared (caret moved, click, shortcut, focus change).
    Cleared,
    /// Whether the monitor is running (false = permission missing).
    Status { active: bool },
}

/// What the user did with the popup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PopupAction {
    Accept,
    Dismiss,
}

pub struct Typing {
    pub buf: TypingBuffer,
    pub last_key_at: Option<Instant>,
    /// Process that received the keystrokes (0 = unknown).
    pub pid: i32,
    /// Bumped on every change, so a fix can tell if the user typed meanwhile.
    pub generation: u64,
}

pub struct Shared {
    typing: Mutex<Typing>,
    popup_rect: Mutex<Option<Rect>>,
}

/// Buffer contents older than this are not trusted for an in-place fix.
pub const BUFFER_MAX_AGE: Duration = Duration::from_secs(120);

/// Poison-tolerant lock: a panic elsewhere must not take the app down.
pub fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl Shared {
    pub fn new() -> Self {
        Self {
            typing: Mutex::new(Typing { buf: TypingBuffer::default(), last_key_at: None, pid: 0, generation: 0 }),
            popup_rect: Mutex::new(None),
        }
    }

    pub fn typing(&self) -> MutexGuard<'_, Typing> {
        lock(&self.typing)
    }

    /// Record a keystroke delivered to process `pid`.
    pub fn apply(&self, key: KeyInput, pid: i32) -> Change {
        let mut t = self.typing();
        let mut cleared = false;
        if pid != 0 && t.pid != 0 && pid != t.pid && !t.buf.is_empty() {
            // Keystrokes went to a different app: what we had is stale.
            t.buf.clear();
            cleared = true;
        }
        let change = t.buf.apply(key);
        if matches!(key, KeyInput::Char(_)) {
            t.last_key_at = Some(Instant::now());
            if pid != 0 {
                t.pid = pid;
            }
        }
        let change = if cleared && change == Change::Unchanged { Change::Cleared } else { change };
        if change != Change::Unchanged {
            t.generation = t.generation.wrapping_add(1);
        }
        change
    }

    pub fn reset(&self) -> Change {
        self.apply(KeyInput::Reset, 0)
    }

    pub fn set_popup_rect(&self, r: Option<Rect>) {
        *lock(&self.popup_rect) = r;
    }

    pub fn popup_contains(&self, x: f64, y: f64) -> bool {
        lock(&self.popup_rect).is_some_and(|r| r.contains(x, y))
    }
}

impl Typing {
    /// Is the buffer recent and still about the app in front?
    pub fn usable_for(&self, frontmost_pid: Option<i32>) -> bool {
        if self.buf.is_empty() {
            return false;
        }
        let fresh = self.last_key_at.is_some_and(|t| t.elapsed() < BUFFER_MAX_AGE);
        let same_app = match frontmost_pid {
            Some(p) if p != 0 && self.pid != 0 => p == self.pid,
            _ => true,
        };
        fresh && same_app
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn switching_apps_clears() {
        let s = Shared::new();
        s.apply(KeyInput::Char('a'), 10);
        s.apply(KeyInput::Char('b'), 10);
        assert_eq!(s.typing().buf.text(), "ab");
        assert_eq!(s.apply(KeyInput::Char('c'), 11), Change::Grew { word_boundary: false });
        assert_eq!(s.typing().buf.text(), "c");
        assert!(s.typing().usable_for(Some(11)));
        assert!(!s.typing().usable_for(Some(10)));
    }

    #[test]
    fn popup_hit_test() {
        let s = Shared::new();
        assert!(!s.popup_contains(1.0, 1.0));
        s.set_popup_rect(Some(Rect { x: 0.0, y: 0.0, w: 10.0, h: 10.0 }));
        assert!(s.popup_contains(5.0, 5.0));
        assert!(!s.popup_contains(11.0, 5.0));
    }
}
