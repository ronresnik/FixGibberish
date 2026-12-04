//! Commands that external tools (Raycast, Alfred, Shortcuts, Keyboard
//! Maestro, scripts…) can send via the `gibberishfix://` URL scheme or the CLI.
//!
//! Security: commands carry no payload. A URL can only trigger one of these
//! fixed actions on text the user already typed/selected; it can never inject
//! arbitrary text.

pub const URL_SCHEME: &str = "gibberishfix";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Command {
    /// Fix the last typed text, or the selection.
    Fix,
    /// Always fix the selection (ignore the typing buffer).
    FixSelection,
    /// Convert the clipboard's text in place.
    ConvertClipboard,
    AutoDetectOn,
    AutoDetectOff,
    AutoDetectToggle,
}

impl Command {
    pub const ALL: &'static [(&'static str, Command)] = &[
        ("fix", Command::Fix),
        ("fix-selection", Command::FixSelection),
        ("convert-clipboard", Command::ConvertClipboard),
        ("auto-detect/on", Command::AutoDetectOn),
        ("auto-detect/off", Command::AutoDetectOff),
        ("auto-detect/toggle", Command::AutoDetectToggle),
    ];

    pub fn name(self) -> &'static str {
        Self::ALL.iter().find(|(_, c)| *c == self).map(|(n, _)| *n).unwrap_or("fix")
    }

    pub fn from_name(name: &str) -> Option<Self> {
        let name = name.trim().trim_matches('/').to_ascii_lowercase();
        Self::ALL.iter().find(|(n, _)| *n == name).map(|(_, c)| *c)
    }

    /// Parse `gibberishfix://<command>` (query strings and fragments are
    /// ignored; anything unknown is rejected).
    pub fn from_url(url: &str) -> Option<Self> {
        if url.len() > 256 {
            return None;
        }
        let (scheme, rest) = url.split_once("://")?;
        if !scheme.eq_ignore_ascii_case(URL_SCHEME) {
            return None;
        }
        let path = rest.split(['?', '#']).next().unwrap_or("");
        Self::from_name(path)
    }

    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    pub fn url(self) -> String {
        format!("{URL_SCHEME}://{}", self.name())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_urls() {
        assert_eq!(Command::from_url("gibberishfix://fix"), Some(Command::Fix));
        assert_eq!(Command::from_url("GibberishFix://fix/"), Some(Command::Fix));
        assert_eq!(Command::from_url("gibberishfix://auto-detect/toggle?x=1"), Some(Command::AutoDetectToggle));
        assert_eq!(Command::from_url("gibberishfix://rm -rf"), None);
        assert_eq!(Command::from_url("https://fix"), None);
        assert_eq!(Command::from_url("fix"), None);
        for (_, c) in Command::ALL {
            assert_eq!(Command::from_url(&c.url()), Some(*c));
        }
    }
}
