//! Switching the active keyboard layout (Text Input Sources). Main thread only.

use core_foundation::array::CFArray;
use core_foundation::base::{CFType, TCFType};
use core_foundation::boolean::CFBoolean;
use core_foundation::dictionary::CFDictionary;
use core_foundation::string::{CFString, CFStringRef};
use fixgibberish_core::Layout;

use super::ffi::*;

fn string_property(src: TISInputSourceRef, key: CFStringRef) -> Option<String> {
    // SAFETY: `src` is a live input source; the property is not retained
    // ("Get" rule) and is a CFString for this key.
    unsafe {
        let p = TISGetInputSourceProperty(src, key);
        (!p.is_null()).then(|| CFString::wrap_under_get_rule(p as CFStringRef).to_string())
    }
}

fn primary_language(src: TISInputSourceRef) -> Option<String> {
    // SAFETY: as above; the languages property is a CFArray of CFString.
    unsafe {
        let p = TISGetInputSourceProperty(src, kTISPropertyInputSourceLanguages);
        if p.is_null() {
            return None;
        }
        let langs: CFArray<CFString> = CFArray::wrap_under_get_rule(p as _);
        langs.get(0).map(|s| s.to_string())
    }
}

/// How well an input source matches the layout our key map assumes.
fn preference(layout: Layout, id: &str) -> i32 {
    match layout {
        // Hebrew-QWERTY is phonetic: different key positions.
        Layout::Hebrew if id.contains("QWERTY") => 0,
        Layout::Hebrew if id.ends_with(".Hebrew") => 3,
        Layout::Hebrew if id.ends_with(".Hebrew-PC") => 2,
        Layout::English if id.contains("Dvorak") || id.contains("Colemak") => 0,
        Layout::English if id.ends_with(".ABC") || id.ends_with(".US") => 3,
        // Our map is the PC (ЙЦУКЕН) layout; Apple's "Russian" differs only in punctuation.
        Layout::Russian if id.contains("Phonetic") => 0,
        Layout::Russian if id.ends_with(".RussianWin") => 3,
        Layout::Russian if id.ends_with(".Russian") => 2,
        _ => 1,
    }
}

fn matches(src: TISInputSourceRef, layout: Layout) -> bool {
    primary_language(src).is_some_and(|l| l.starts_with(layout.code()))
}

pub fn select_layout(layout: Layout) -> Result<(), String> {
    // SAFETY: TIS calls on the main thread with valid CF objects; every
    // "Create"/"Copy" result is wrapped with the create rule (released on drop).
    unsafe {
        let current = TISCopyCurrentKeyboardInputSource();
        if !current.is_null() {
            let current = CFType::wrap_under_create_rule(current);
            if matches(current.as_CFTypeRef(), layout) {
                return Ok(());
            }
        }

        let props = CFDictionary::from_CFType_pairs(&[
            (
                CFString::wrap_under_get_rule(kTISPropertyInputSourceCategory).as_CFType(),
                CFString::wrap_under_get_rule(kTISCategoryKeyboardInputSource).as_CFType(),
            ),
            (
                CFString::wrap_under_get_rule(kTISPropertyInputSourceIsSelectCapable).as_CFType(),
                CFBoolean::true_value().as_CFType(),
            ),
        ]);
        let list = TISCreateInputSourceList(props.as_concrete_TypeRef(), false);
        if list.is_null() {
            return Err("Could not read the keyboard list".into());
        }
        let list: CFArray<CFType> = CFArray::wrap_under_create_rule(list);

        let best = list
            .iter()
            .filter(|s| matches(s.as_CFTypeRef(), layout))
            .map(|s| {
                let id = string_property(s.as_CFTypeRef(), kTISPropertyInputSourceID).unwrap_or_default();
                (preference(layout, &id), s.clone())
            })
            .filter(|(score, _)| *score > 0)
            .max_by_key(|(score, _)| *score);

        match best {
            Some((_, src)) => match TISSelectInputSource(src.as_CFTypeRef()) {
                0 => Ok(()),
                status => Err(format!("macOS refused to switch keyboard (error {status})")),
            },
            None => {
                Err(format!("No {layout} keyboard is enabled. Add it in System Settings → Keyboard → Input Sources."))
            }
        }
    }
}
