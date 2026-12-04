//! Key-position based conversion between keyboard layouts: US-QWERTY,
//! Israeli Hebrew (SI-1452) and Russian (ЙЦУКЕН, the standard "PC" layout).
//!
//! The conversion answers: "what would these *same physical keys* have produced
//! in the other layout?" Every character is mapped to the physical key (and
//! Shift state) that typed it in the source layout, then to what that key
//! types in the target layout. It maps punctuation too (e.g. the `,` key types
//! `ת` in Hebrew and `б` in Russian).

use std::fmt;

/// A keyboard layout the user can type in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Layout {
    English,
    Hebrew,
    Russian,
}

impl Layout {
    pub const ALL: [Layout; 3] = [Layout::English, Layout::Hebrew, Layout::Russian];

    /// ISO 639-1 code.
    pub const fn code(self) -> &'static str {
        match self {
            Layout::English => "en",
            Layout::Hebrew => "he",
            Layout::Russian => "ru",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "en" | "english" => Some(Layout::English),
            "he" | "hebrew" | "iw" => Some(Layout::Hebrew),
            "ru" | "russian" => Some(Layout::Russian),
            _ => None,
        }
    }

    /// Is `c` a letter of this layout's script?
    pub fn is_letter(self, c: char) -> bool {
        script_of(c) == Some(self)
    }
}

impl fmt::Display for Layout {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Layout::English => "English",
            Layout::Hebrew => "Hebrew",
            Layout::Russian => "Russian",
        })
    }
}

/// A pair of layouts the user switches between. Conversion works both ways.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Pair {
    HebrewEnglish,
    RussianEnglish,
    RussianHebrew,
}

impl Pair {
    pub const ALL: [Pair; 3] = [Pair::HebrewEnglish, Pair::RussianEnglish, Pair::RussianHebrew];

    pub const fn layouts(self) -> (Layout, Layout) {
        match self {
            Pair::HebrewEnglish => (Layout::Hebrew, Layout::English),
            Pair::RussianEnglish => (Layout::Russian, Layout::English),
            Pair::RussianHebrew => (Layout::Russian, Layout::Hebrew),
        }
    }

    /// Stable identifier used in the settings file, e.g. `he-en`.
    pub const fn code(self) -> &'static str {
        match self {
            Pair::HebrewEnglish => "he-en",
            Pair::RussianEnglish => "ru-en",
            Pair::RussianHebrew => "ru-he",
        }
    }

    /// Accepts either order: `he-en` and `en-he` are the same pair.
    pub fn from_code(code: &str) -> Option<Self> {
        let (a, b) = code.split_once('-')?;
        let (a, b) = (Layout::from_code(a)?, Layout::from_code(b)?);
        Pair::ALL.into_iter().find(|p| p.layouts() == (a, b) || p.layouts() == (b, a))
    }

    pub fn contains(self, l: Layout) -> bool {
        let (a, b) = self.layouts();
        a == l || b == l
    }

    /// The other layout of the pair, if `l` is in it.
    pub fn partner(self, l: Layout) -> Option<Layout> {
        let (a, b) = self.layouts();
        if l == a {
            Some(b)
        } else if l == b {
            Some(a)
        } else {
            None
        }
    }
}

impl fmt::Display for Pair {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (a, b) = self.layouts();
        write!(f, "{a} ⇄ {b}")
    }
}

/// The set of layout pairs the user has enabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Profiles(u8);

impl Default for Profiles {
    /// Hebrew ⇄ English only.
    fn default() -> Self {
        Self::of(&[Pair::HebrewEnglish])
    }
}

impl Profiles {
    pub const fn none() -> Self {
        Self(0)
    }

    pub fn all() -> Self {
        Self::of(&Pair::ALL)
    }

    pub fn of(pairs: &[Pair]) -> Self {
        let mut p = Self::none();
        for &pair in pairs {
            p.set(pair, true);
        }
        p
    }

    const fn bit(pair: Pair) -> u8 {
        1 << pair as u8
    }

    pub fn contains(self, pair: Pair) -> bool {
        self.0 & Self::bit(pair) != 0
    }

    pub fn set(&mut self, pair: Pair, on: bool) {
        if on {
            self.0 |= Self::bit(pair);
        } else {
            self.0 &= !Self::bit(pair);
        }
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub fn pairs(self) -> impl Iterator<Item = Pair> {
        Pair::ALL.into_iter().filter(move |&p| self.contains(p))
    }

    /// Layouts text typed in `from` may have been meant for, in a stable order.
    pub fn targets(self, from: Layout) -> impl Iterator<Item = Layout> {
        self.pairs().filter_map(move |p| p.partner(from))
    }

    /// Is `l` part of any enabled pair?
    pub fn uses(self, l: Layout) -> bool {
        self.pairs().any(|p| p.contains(l))
    }
}

/// A physical key: what it types on US-QWERTY without Shift, plus Shift.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Key {
    base: char,
    shift: bool,
}

const fn key(base: char, shift: bool) -> Option<Key> {
    Some(Key { base, shift })
}

/// US-QWERTY punctuation keys: (unshifted, shifted).
const US_PUNCT: [(char, char); 8] =
    [('`', '~'), ('[', '{'), (']', '}'), (';', ':'), ('\'', '"'), (',', '<'), ('.', '>'), ('/', '?')];

/// Hebrew (SI-1452): (key, character typed without Shift). With Shift, the
/// letter keys type Latin capitals.
const HE_KEYS: [(char, char); 32] = [
    ('`', ';'),
    ('q', '/'),
    ('w', '\''),
    ('e', 'ק'),
    ('r', 'ר'),
    ('t', 'א'),
    ('y', 'ט'),
    ('u', 'ו'),
    ('i', 'ן'),
    ('o', 'ם'),
    ('p', 'פ'),
    ('a', 'ש'),
    ('s', 'ד'),
    ('d', 'ג'),
    ('f', 'כ'),
    ('g', 'ע'),
    ('h', 'י'),
    ('j', 'ח'),
    ('k', 'ל'),
    ('l', 'ך'),
    (';', 'ף'),
    ('\'', ','),
    ('z', 'ז'),
    ('x', 'ס'),
    ('c', 'ב'),
    ('v', 'ה'),
    ('b', 'נ'),
    ('n', 'מ'),
    ('m', 'צ'),
    (',', 'ת'),
    ('.', 'ץ'),
    ('/', '.'),
];

/// Russian (ЙЦУКЕН): (key, lowercase character). With Shift the letters are
/// capitalised, and `/` types `,` instead of `.`.
const RU_KEYS: [(char, char); 34] = [
    ('`', 'ё'),
    ('q', 'й'),
    ('w', 'ц'),
    ('e', 'у'),
    ('r', 'к'),
    ('t', 'е'),
    ('y', 'н'),
    ('u', 'г'),
    ('i', 'ш'),
    ('o', 'щ'),
    ('p', 'з'),
    ('[', 'х'),
    (']', 'ъ'),
    ('a', 'ф'),
    ('s', 'ы'),
    ('d', 'в'),
    ('f', 'а'),
    ('g', 'п'),
    ('h', 'р'),
    ('j', 'о'),
    ('k', 'л'),
    ('l', 'д'),
    (';', 'ж'),
    ('\'', 'э'),
    ('z', 'я'),
    ('x', 'ч'),
    ('c', 'с'),
    ('v', 'м'),
    ('b', 'и'),
    ('n', 'т'),
    ('m', 'ь'),
    (',', 'б'),
    ('.', 'ю'),
    ('/', '.'),
];

fn find_by_key(table: &[(char, char)], k: char) -> Option<char> {
    table.iter().find(|&&(key, _)| key == k).map(|&(_, c)| c)
}

fn find_by_char(table: &[(char, char)], c: char) -> Option<char> {
    table.iter().find(|&&(_, ch)| ch == c).map(|&(key, _)| key)
}

/// Lowercase a Cyrillic letter (including Ё) without allocating.
fn ru_lower(c: char) -> char {
    match c {
        'А'..='Я' => char::from_u32(c as u32 + 0x20).unwrap_or(c),
        'Ё' => 'ё',
        _ => c,
    }
}

fn ru_upper(c: char) -> char {
    match c {
        'а'..='я' => char::from_u32(c as u32 - 0x20).unwrap_or(c),
        'ё' => 'Ё',
        _ => c,
    }
}

/// The key (and Shift state) that types `c` in `layout`.
fn to_key(layout: Layout, c: char) -> Option<Key> {
    match layout {
        Layout::English => {
            if c.is_ascii_lowercase() {
                return key(c, false);
            }
            if c.is_ascii_uppercase() {
                return key(c.to_ascii_lowercase(), true);
            }
            US_PUNCT.iter().find_map(|&(base, shifted)| {
                if c == base {
                    key(base, false)
                } else if c == shifted {
                    key(base, true)
                } else {
                    None
                }
            })
        }
        Layout::Hebrew => {
            if c.is_ascii_uppercase() {
                return key(c.to_ascii_lowercase(), true);
            }
            find_by_char(&HE_KEYS, c).and_then(|k| key(k, false))
        }
        Layout::Russian => match c {
            '.' => key('/', false),
            ',' => key('/', true),
            _ => {
                let lower = ru_lower(c);
                let k = find_by_char(&RU_KEYS, lower).filter(|&k| k != '/')?;
                key(k, lower != c)
            }
        },
    }
}

/// What `k` types in `layout`, if it types anything we map.
fn from_key(layout: Layout, k: Key) -> Option<char> {
    match layout {
        Layout::English => {
            if k.base.is_ascii_lowercase() {
                return Some(if k.shift { k.base.to_ascii_uppercase() } else { k.base });
            }
            US_PUNCT.iter().find(|&&(base, _)| base == k.base).map(|&(base, sh)| if k.shift { sh } else { base })
        }
        // Shift+letter would give a Latin capital, but a capital in the source
        // usually means sentence case or Caps Lock, so map it to the letter.
        Layout::Hebrew if k.shift && !k.base.is_ascii_lowercase() => None,
        Layout::Hebrew => find_by_key(&HE_KEYS, k.base),
        Layout::Russian => match (k.base, k.shift) {
            ('/', false) => Some('.'),
            ('/', true) => Some(','),
            (base, shift) => find_by_key(&RU_KEYS, base).map(|c| if shift { ru_upper(c) } else { c }),
        },
    }
}

/// Convert one character typed with `from` active into what the same key
/// would have typed with `to` active. Unmapped characters pass through.
#[inline]
pub fn convert_char(c: char, from: Layout, to: Layout) -> char {
    if from == to {
        return c;
    }
    to_key(from, c).and_then(|k| from_key(to, k)).unwrap_or(c)
}

/// Is `c` one of the 27 Hebrew letters (including final forms)?
#[inline]
pub const fn is_hebrew_letter(c: char) -> bool {
    matches!(c, '\u{05D0}'..='\u{05EA}')
}

/// Is `c` a letter of the Russian alphabet (either case, including Ё)?
#[inline]
pub const fn is_russian_letter(c: char) -> bool {
    matches!(c, '\u{0410}'..='\u{044F}' | 'ё' | 'Ё')
}

/// Which script a character belongs to, if it is a letter of one of our layouts.
#[inline]
pub fn script_of(c: char) -> Option<Layout> {
    if c.is_ascii_alphabetic() {
        Some(Layout::English)
    } else if is_hebrew_letter(c) {
        Some(Layout::Hebrew)
    } else if is_russian_letter(c) {
        Some(Layout::Russian)
    } else {
        None
    }
}

/// Convert `text`, which was typed while `from` was the active layout, into
/// what the same keystrokes would have produced in `to`.
///
/// Letters of other scripts are left untouched (in the Hebrew layout,
/// Shift+letter produces Latin capitals, so they are already "correct").
pub fn convert(text: &str, from: Layout, to: Layout) -> String {
    let mut out = String::with_capacity(text.len() * 2);
    out.extend(text.chars().map(|c| convert_char(c, from, to)));
    out
}

/// The layout most of the letters in `text` were typed in (`None` on a tie
/// or if there are no letters).
pub fn dominant_layout(text: &str) -> Option<Layout> {
    let mut counts = [0usize; 3];
    for c in text.chars() {
        if let Some(l) = script_of(c) {
            counts[l as usize] += 1;
        }
    }
    let max = *counts.iter().max()?;
    if max == 0 || counts.iter().filter(|&&n| n == max).count() > 1 {
        return None;
    }
    Layout::ALL.into_iter().find(|&l| counts[l as usize] == max)
}

#[cfg(test)]
mod tests {
    use super::*;
    use Layout::*;

    #[test]
    fn hebrew_typed_on_english_layout() {
        let typed = "tbh fu,c gfahu ctbdkh, napy cgcrh,";
        assert_eq!(convert(typed, English, Hebrew), "אני כותב עכשיו באנגלית משפט בעברית");
        assert_eq!(dominant_layout(typed), Some(English));
    }

    #[test]
    fn english_typed_on_hebrew_layout() {
        let typed = "שצ מם' 'רןאןמע ןמ יקנרק' ש דקמאקמבק ןמ קמעךןדי";
        assert_eq!(convert(typed, Hebrew, English), "am now writing in hebrew a sentence in english");
        assert_eq!(dominant_layout(typed), Some(Hebrew));
    }

    #[test]
    fn russian_and_english() {
        assert_eq!(convert("ghbdtn? vbh", English, Russian), "привет, мир");
        assert_eq!(convert("Ghbdtn", English, Russian), "Привет");
        assert_eq!(convert("руддщ цщкдв", Russian, English), "hello world");
        assert_eq!(convert("Руддщ, цщкдв.", Russian, English), "Hello? world/");
        assert_eq!(convert("[jhjibq ltym", English, Russian), "хороший день");
        assert_eq!(convert("`krf", English, Russian), "ёлка");
    }

    #[test]
    fn russian_and_hebrew() {
        // שלום typed on the Russian layout, and back.
        assert_eq!(convert("флгщ", Russian, Hebrew), "שלום");
        assert_eq!(convert("שלום", Hebrew, Russian), "флгщ");
        // привет typed on the Hebrew layout.
        assert_eq!(convert("עינגאמ", Hebrew, Russian), "привет");
        assert_eq!(convert("привет", Russian, Hebrew), "עינגאמ");
    }

    #[test]
    fn round_trip_is_identity_for_lowercase() {
        let en = "the quick brown fox jumps over the lazy dog,./;'`";
        for to in [Hebrew, Russian] {
            assert_eq!(convert(&convert(en, English, to), to, English), en, "{to}");
        }
        let ru = "съешь же ещё этих мягких французских булок, да выпей чаю.";
        assert_eq!(convert(&convert(ru, Russian, English), English, Russian), ru);
    }

    #[test]
    fn hebrew_mapping_is_a_bijection() {
        let keys = "`qwertyuiop asdfghjkl;' zxcvbnm,./";
        let mut seen = std::collections::HashSet::new();
        for k in keys.chars().filter(|c| !c.is_whitespace()) {
            let h = convert_char(k, English, Hebrew);
            assert_ne!(h, k, "key {k:?} must map");
            assert!(seen.insert(h), "duplicate hebrew target {h:?}");
            assert_eq!(convert_char(h, Hebrew, English), k);
        }
        for c in '\u{05D0}'..='\u{05EA}' {
            assert_ne!(convert_char(c, Hebrew, English), c, "hebrew letter {c} unmapped");
        }
    }

    #[test]
    fn every_russian_letter_maps() {
        for c in ('а'..='я').chain(['ё', 'Ё']).chain('А'..='Я') {
            let e = convert_char(c, Russian, English);
            assert!(e.is_ascii_graphic(), "{c} -> {e:?}");
            assert_eq!(convert_char(e, English, Russian), c);
        }
    }

    #[test]
    fn digits_spaces_and_other_scripts_untouched() {
        assert_eq!(convert("123 שלום", English, Hebrew), "123 שלום");
        assert_eq!(convert("ABC 42", Hebrew, English), "ABC 42");
        assert_eq!(convert("", Hebrew, English), "");
        assert_eq!(convert("abc мир", Russian, English), "abc vbh");
        assert_eq!(convert("x", English, English), "x");
        assert_eq!(dominant_layout("1234 !?"), None);
        assert_eq!(dominant_layout("ab שש"), None);
        assert_eq!(dominant_layout("мир a"), Some(Russian));
    }

    #[test]
    fn uppercase_maps_like_lowercase_into_hebrew() {
        assert_eq!(convert("Tbh", English, Hebrew), "אני");
    }

    #[test]
    fn pairs_and_profiles() {
        assert_eq!(Pair::from_code("en-he"), Some(Pair::HebrewEnglish));
        assert_eq!(Pair::from_code("he-ru"), Some(Pair::RussianHebrew));
        assert_eq!(Pair::from_code("en-en"), None);
        let p = Profiles::default();
        assert_eq!(p.targets(English).collect::<Vec<_>>(), [Hebrew]);
        assert_eq!(p.targets(Russian).count(), 0);
        let all = Profiles::all();
        assert_eq!(all.targets(English).collect::<Vec<_>>(), [Hebrew, Russian]);
        assert_eq!(all.targets(Russian).collect::<Vec<_>>(), [English, Hebrew]);
    }
}
