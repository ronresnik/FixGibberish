//! The actual "fix it" operation. Runs on a short-lived worker thread because
//! it waits for the target app between synthetic events.

use std::thread;
use std::time::{Duration, Instant};

use gibberishfix_core::{Detector, Layout, Profiles, Run};

use crate::platform::{self, clipboard};

/// Text up to this many chars (and without newlines) is typed as synthetic
/// key events; longer text is pasted via a temporary clipboard swap.
const TYPE_LIMIT: usize = 64;
/// How long the target app gets to react to ⌘C before we give up.
const COPY_TIMEOUT: Duration = Duration::from_millis(350);
/// How long the target app gets to read the clipboard after ⌘V before we
/// restore the user's clipboard.
const PASTE_SETTLE: Duration = Duration::from_millis(300);
const MODIFIER_WAIT: Duration = Duration::from_millis(1200);

#[derive(Debug)]
pub enum Job {
    /// Replace the last `run.len` typed characters with `run.converted`.
    Buffer(Run),
    /// Copy the selection, convert it, paste it back.
    Selection(Profiles),
}

#[derive(Debug)]
pub enum Outcome {
    Buffer(Run),
    Selection {
        to: Layout,
    },
    /// Nothing selected / nothing convertible.
    Nothing,
}

pub fn run(job: Job) -> Outcome {
    // The hotkey's modifiers are usually still held; synthetic Backspace with
    // ⌥ held would delete a word, ⌘V with ⌃⇧ held is a different shortcut.
    platform::wait_for_modifiers_release(MODIFIER_WAIT);
    match job {
        Job::Buffer(run) => {
            platform::send_backspaces(run.len);
            thread::sleep(Duration::from_millis(15));
            insert_text(&run.converted);
            Outcome::Buffer(run)
        }
        Job::Selection(profiles) => fix_selection(profiles),
    }
}

/// Insert text at the caret of the focused app.
fn insert_text(text: &str) {
    if text.chars().count() <= TYPE_LIMIT && !text.contains(['\n', '\r']) {
        platform::type_text(text);
    } else {
        paste_text(text);
    }
}

/// Paste `text` through the clipboard, then put the user's clipboard back —
/// unless something else wrote to it in the meantime.
fn paste_text(text: &str) {
    let saved = clipboard::snapshot();
    let ours = clipboard::set_text(text);
    platform::press_paste();
    thread::sleep(PASTE_SETTLE);
    if clipboard::change_count() == ours {
        clipboard::restore(saved);
    }
}

fn fix_selection(profiles: Profiles) -> Outcome {
    let saved = clipboard::snapshot();
    let before = clipboard::change_count();
    platform::press_copy();

    let deadline = Instant::now() + COPY_TIMEOUT;
    while clipboard::change_count() == before {
        if Instant::now() >= deadline {
            // Nothing selected (or the app ignored ⌘C): clipboard untouched.
            return Outcome::Nothing;
        }
        thread::sleep(Duration::from_millis(10));
    }

    let converted = clipboard::get_text().and_then(|t| Detector::new().convert_auto(&t, profiles));
    let Some((_, to, converted)) = converted else {
        clipboard::restore(saved);
        return Outcome::Nothing;
    };
    let ours = clipboard::set_text(&converted);
    platform::press_paste();
    thread::sleep(PASTE_SETTLE);
    if clipboard::change_count() == ours {
        clipboard::restore(saved);
    }
    Outcome::Selection { to }
}

/// Convert the clipboard's text in place (menu / URL action). Returns the
/// layout converted to.
pub fn convert_clipboard(profiles: Profiles) -> Option<Layout> {
    let (_, to, converted) = Detector::new().convert_auto(&clipboard::get_text()?, profiles)?;
    clipboard::set_text(&converted);
    Some(to)
}
