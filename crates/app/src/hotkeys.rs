//! Shortcut presets offered in the menu. Any other `global-hotkey` spec can be
//! set by editing the config file.

pub struct Preset {
    /// Human-readable label for the menu.
    pub label: &'static str,
    /// `global-hotkey` spec.
    pub spec: &'static str,
}

#[cfg(target_os = "macos")]
pub const PRESETS: &[Preset] = &[
    Preset { label: "⌃⇧Space", spec: "ctrl+shift+Space" },
    Preset { label: "⌥⇧Space", spec: "alt+shift+Space" },
    Preset { label: "⌃⌥⌘Space", spec: "ctrl+alt+super+Space" },
    Preset { label: "F13", spec: "F13" },
];

#[cfg(not(target_os = "macos"))]
pub const PRESETS: &[Preset] = &[
    Preset { label: "Ctrl+Shift+Space", spec: "ctrl+shift+Space" },
    Preset { label: "Ctrl+Alt+Space", spec: "ctrl+alt+Space" },
    Preset { label: "Pause", spec: "Pause" },
    Preset { label: "F13", spec: "F13" },
];

/// Label for a spec: the preset label if it is one, else the raw spec.
pub fn label(spec: &str) -> String {
    PRESETS
        .iter()
        .find(|p| p.spec.eq_ignore_ascii_case(spec))
        .map(|p| p.label.to_string())
        .unwrap_or_else(|| spec.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn presets_parse() {
        for p in PRESETS {
            global_hotkey::hotkey::HotKey::from_str(p.spec).unwrap();
        }
    }
}
