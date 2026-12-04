//! User settings, persisted as a small JSON file in the per-user config dir.

use std::fs;
use std::io::Write;
use std::path::PathBuf;

use fixgibberish_core::{Pair, Profiles};
use serde::{Deserialize, Serialize};

pub const APP_NAME: &str = "FixGibberish";
const FILE_NAME: &str = "config.json";
/// Refuse to parse anything larger than this (the real file is ~200 bytes).
const MAX_CONFIG_BYTES: u64 = 64 * 1024;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Global shortcut, in `global-hotkey` syntax, e.g. `ctrl+shift+Space`.
    pub hotkey: String,
    /// Watch typing and offer a fix when the wrong layout is detected.
    pub auto_detect: bool,
    /// When detection is near-certain, fix immediately instead of asking.
    pub auto_correct: bool,
    /// After fixing, switch the system keyboard to the layout you meant.
    pub switch_layout: bool,
    /// Enabled layout pairs, e.g. `["he-en", "ru-en"]`.
    pub pairs: Vec<String>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            hotkey: crate::hotkeys::PRESETS[0].spec.to_string(),
            auto_detect: true,
            auto_correct: false,
            switch_layout: true,
            pairs: Profiles::default().pairs().map(|p| p.code().to_string()).collect(),
        }
    }
}

impl Config {
    /// The enabled pairs; unknown entries are ignored, and an empty or
    /// invalid list falls back to the default (Hebrew ⇄ English).
    pub fn profiles(&self) -> Profiles {
        let pairs: Vec<Pair> = self.pairs.iter().filter_map(|c| Pair::from_code(c)).collect();
        if pairs.is_empty() {
            Profiles::default()
        } else {
            Profiles::of(&pairs)
        }
    }

    pub fn set_profiles(&mut self, p: Profiles) {
        self.pairs = p.pairs().map(|p| p.code().to_string()).collect();
    }

    pub fn path() -> Option<PathBuf> {
        dirs::config_dir().map(|d| d.join(APP_NAME).join(FILE_NAME))
    }

    /// Load settings; any problem (missing, too large, malformed) yields the
    /// defaults rather than failing to start.
    pub fn load() -> Self {
        let Some(path) = Self::path() else {
            return Self::default();
        };
        match fs::metadata(&path) {
            Ok(m) if m.len() <= MAX_CONFIG_BYTES => {}
            _ => return Self::default(),
        }
        fs::read_to_string(&path).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
    }

    /// Atomically persist settings (write temp file, then rename).
    pub fn save(&self) -> std::io::Result<()> {
        let path = Self::path().ok_or_else(|| std::io::Error::new(std::io::ErrorKind::NotFound, "no config dir"))?;
        let dir = path.parent().expect("config path has a parent");
        fs::create_dir_all(dir)?;
        let tmp = dir.join(format!(".{FILE_NAME}.tmp"));
        {
            let mut f = fs::File::create(&tmp)?;
            f.write_all(serde_json::to_string_pretty(self)?.as_bytes())?;
            f.sync_all()?;
        }
        fs::rename(&tmp, &path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_json_fills_defaults() {
        let c: Config = serde_json::from_str(r#"{"auto_correct": true}"#).unwrap();
        assert!(c.auto_correct);
        assert!(c.auto_detect);
        assert_eq!(c.hotkey, Config::default().hotkey);
    }

    #[test]
    fn pairs_round_trip_and_fallback() {
        let c: Config = serde_json::from_str(r#"{"pairs": ["en-ru", "bogus", "he-ru"]}"#).unwrap();
        let p = c.profiles();
        assert!(p.contains(Pair::RussianEnglish) && p.contains(Pair::RussianHebrew));
        assert!(!p.contains(Pair::HebrewEnglish));
        let mut d = Config::default();
        assert_eq!(d.profiles(), Profiles::default());
        d.set_profiles(p);
        assert_eq!(d.pairs, ["ru-en", "ru-he"]);
        d.pairs.clear();
        assert_eq!(d.profiles(), Profiles::default());
    }

    #[test]
    fn unknown_fields_are_ignored() {
        let c: Config = serde_json::from_str(r#"{"future_option": 1}"#).unwrap();
        assert_eq!(c, Config::default());
    }
}
