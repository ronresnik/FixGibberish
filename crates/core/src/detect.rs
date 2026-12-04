//! Wrong-layout detection.
//!
//! For a run of text we score two readings — the text as typed, and the same
//! keystrokes in another layout — with a tiny per-language model:
//!
//! * a character-bigram model (with word-boundary symbols), trained at startup
//!   from an embedded frequency-ordered word list. It naturally penalises
//!   things that never occur in real words: Hebrew final letters mid-word
//!   (`מם'רן`), punctuation inside Latin words (`fu,c`), etc.
//! * a dictionary bonus for known words (Hebrew: also after stripping the
//!   common one-letter prefixes ו ה ב ל מ ש כ).
//!
//! The verdict is deliberately conservative: a false "you typed in the wrong
//! layout" is far more annoying than a missed one.

use std::collections::HashSet;

use crate::buffer::Run;
use crate::layout::{convert, is_hebrew_letter, is_russian_letter, script_of, Layout, Profiles};

const EN_WORDS: &str = include_str!("lexicon/en.txt");
const HE_WORDS: &str = include_str!("lexicon/he.txt");
const RU_WORDS: &str = include_str!("lexicon/ru.txt");

/// Floor for a single transition log-probability, so one odd character cannot
/// dominate a long word.
const LOGP_FLOOR: f32 = -8.0;
/// Added to the per-transition score of a dictionary word.
const DICT_BONUS: f32 = 2.5;
const HEBREW_PREFIXES: &[char] = &['ו', 'ה', 'ב', 'ל', 'מ', 'ש', 'כ'];

/// How sure we are that the text was typed in the wrong layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Verdict {
    /// Looks fine as typed (or too little evidence).
    Fine,
    /// Probably wrong: offer a fix.
    Suggest,
    /// Almost certainly wrong: safe to fix without asking (if enabled).
    AutoFix,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Assessment {
    pub verdict: Verdict,
    /// Length-weighted mean score of the text as typed.
    pub typed_score: f32,
    /// Same for the converted reading.
    pub converted_score: f32,
    pub typed_dict_hits: usize,
    pub converted_dict_hits: usize,
    /// Tokens that took part in scoring.
    pub tokens: usize,
    pub letters: usize,
}

struct LangModel {
    words: HashSet<&'static str>,
    /// n×n row-major log P(next | prev).
    logp: Vec<f32>,
    n: usize,
}

impl LangModel {
    fn english() -> Self {
        Self::train(EN_WORDS, 29, en_sym)
    }

    fn hebrew() -> Self {
        Self::train(HE_WORDS, 31, he_sym)
    }

    fn russian() -> Self {
        Self::train(RU_WORDS, 35, ru_sym)
    }

    fn train(list: &'static str, n: usize, sym: fn(char) -> usize) -> Self {
        let boundary = n - 2;
        let mut counts = vec![0f32; n * n];
        let mut words = HashSet::new();
        for (rank, w) in list.lines().map(str::trim).filter(|w| !w.is_empty()).enumerate() {
            if !words.insert(w) {
                continue;
            }
            // More frequent words (earlier in the list) weigh more.
            let weight = 1.0 / (1.0 + rank as f32 / 300.0);
            let mut prev = boundary;
            for c in w.chars() {
                let s = sym(c);
                counts[prev * n + s] += weight;
                prev = s;
            }
            counts[prev * n + boundary] += weight;
        }
        let alpha = 0.05f32;
        let mut logp = vec![0f32; n * n];
        for a in 0..n {
            let row = &counts[a * n..(a + 1) * n];
            let total: f32 = row.iter().sum::<f32>() + alpha * n as f32;
            for b in 0..n {
                logp[a * n + b] = ((row[b] + alpha) / total).ln().max(LOGP_FLOOR);
            }
        }
        Self { words, logp, n }
    }

    /// Mean transition log-probability of `word` (including boundaries).
    fn bigram_score(&self, word: &str, sym: fn(char) -> usize) -> f32 {
        let boundary = self.n - 2;
        let (mut sum, mut count) = (0f32, 0usize);
        let mut prev = boundary;
        for c in word.chars() {
            let s = sym(c);
            sum += self.logp[prev * self.n + s];
            count += 1;
            prev = s;
        }
        sum += self.logp[prev * self.n + boundary];
        count += 1;
        sum / count as f32
    }
}

fn en_sym(c: char) -> usize {
    match c.to_ascii_lowercase() {
        c @ 'a'..='z' => c as usize - 'a' as usize,
        '\'' => 26,
        _ => 28, // OTHER (27 = boundary)
    }
}

fn he_sym(c: char) -> usize {
    match c {
        '\u{05D0}'..='\u{05EA}' => c as usize - 0x05D0,
        '\'' => 27,
        '"' => 28,
        _ => 30, // OTHER (29 = boundary)
    }
}

fn ru_sym(c: char) -> usize {
    match c {
        'а'..='я' => c as usize - 'а' as usize,
        'А'..='Я' => c as usize - 'А' as usize,
        'ё' | 'Ё' => 32,
        _ => 34, // OTHER (33 = boundary)
    }
}

/// Lowercase Russian text for dictionary lookups.
fn ru_lowercase(word: &str) -> String {
    word.chars().flat_map(char::to_lowercase).collect()
}

/// Scores text in each layout and decides whether it was mistyped.
pub struct Detector {
    en: LangModel,
    he: LangModel,
    ru: LangModel,
}

impl Default for Detector {
    fn default() -> Self {
        Self::new()
    }
}

impl Detector {
    /// Builds the models (well under a millisecond, a few KB of memory).
    pub fn new() -> Self {
        Self { en: LangModel::english(), he: LangModel::hebrew(), ru: LangModel::russian() }
    }

    fn model(&self, lang: Layout) -> (&LangModel, fn(char) -> usize) {
        match lang {
            Layout::English => (&self.en, en_sym),
            Layout::Hebrew => (&self.he, he_sym),
            Layout::Russian => (&self.ru, ru_sym),
        }
    }

    fn in_dict(&self, word: &str, lang: Layout) -> bool {
        match lang {
            Layout::English => {
                if word.bytes().any(|b| b.is_ascii_uppercase()) {
                    self.en.words.contains(word.to_ascii_lowercase().as_str())
                } else {
                    self.en.words.contains(word)
                }
            }
            Layout::Hebrew => {
                if self.he.words.contains(word) {
                    return true;
                }
                // Strip up to two prefix letters: "ובבית" -> "בבית" -> "בית".
                let mut rest = word;
                for _ in 0..2 {
                    let mut it = rest.chars();
                    match it.next() {
                        Some(c) if HEBREW_PREFIXES.contains(&c) => {
                            rest = it.as_str();
                            if rest.chars().count() >= 2 && self.he.words.contains(rest) {
                                return true;
                            }
                        }
                        _ => break,
                    }
                }
                false
            }
            Layout::Russian => self.ru.words.contains(word) || self.ru.words.contains(ru_lowercase(word).as_str()),
        }
    }

    fn token_score(&self, token: &str, lang: Layout) -> (f32, bool) {
        let (m, sym) = self.model(lang);
        let dict = self.in_dict(token, lang);
        let s = m.bigram_score(token, sym) + if dict { DICT_BONUS } else { 0.0 };
        (s, dict)
    }

    /// Assess `typed` (typed with `from` active) against its conversion to `to`.
    pub fn assess(&self, typed: &str, from: Layout, to: Layout) -> Assessment {
        let converted = convert(typed, from, to);
        self.assess_pair(typed, &converted, from, to)
    }

    /// Like [`assess`](Self::assess) when the conversion is already known.
    pub fn assess_pair(&self, typed: &str, converted: &str, from: Layout, to: Layout) -> Assessment {
        let mut a = Assessment {
            verdict: Verdict::Fine,
            typed_score: 0.0,
            converted_score: 0.0,
            typed_dict_hits: 0,
            converted_dict_hits: 0,
            tokens: 0,
            letters: 0,
        };
        let (mut wsum, mut ts, mut cs) = (0f32, 0f32, 0f32);

        // Conversion maps no character to/from whitespace, so tokens align.
        for (t_raw, c_raw) in typed.split_whitespace().zip(converted.split_whitespace()) {
            if skip_token(t_raw, from) {
                continue;
            }
            let t = trim_punct(t_raw);
            let c = trim_punct(c_raw);
            let letters = t.chars().filter(|&ch| from.is_letter(ch)).count();
            if t.is_empty() || c.is_empty() || letters == 0 {
                continue;
            }
            let (t_score, t_dict) = self.token_score(t, from);
            let (c_score, c_dict) = self.token_score(c, to);
            let w = t.chars().count() as f32;
            wsum += w;
            ts += t_score * w;
            cs += c_score * w;
            a.tokens += 1;
            a.letters += letters;
            a.typed_dict_hits += t_dict as usize;
            a.converted_dict_hits += c_dict as usize;
        }
        if a.tokens == 0 {
            return a;
        }
        a.typed_score = ts / wsum;
        a.converted_score = cs / wsum;
        a.verdict = verdict(&a);
        a
    }
}

impl Detector {
    /// Which enabled layout was text typed in `from` most likely meant for?
    /// With one candidate that is the answer; with several, the one whose
    /// reading scores best. `None` if no enabled pair contains `from`.
    pub fn choose_target(&self, typed: &str, from: Layout, profiles: Profiles) -> Option<Layout> {
        let mut best: Option<(Layout, (usize, f32))> = None;
        let mut candidates = profiles.targets(from).peekable();
        let first = *candidates.peek()?;
        for to in candidates {
            let a = self.assess(typed, from, to);
            let key = (a.converted_dict_hits, a.converted_score);
            if best.is_none_or(|(_, b)| key.0 > b.0 || (key.0 == b.0 && key.1 > b.1)) {
                best = Some((to, key));
            }
        }
        Some(best.map_or(first, |(l, _)| l))
    }

    /// Detect the source layout from the text itself, pick the most likely
    /// target among the enabled pairs and convert. `None` if the text has no
    /// letters of an enabled layout.
    pub fn convert_auto(&self, text: &str, profiles: Profiles) -> Option<(Layout, Layout, String)> {
        let from = crate::layout::dominant_layout(text)?;
        let to = self.choose_target(text, from, profiles)?;
        Some((from, to, convert(text, from, to)))
    }

    /// Does this single word look mistyped (better in `to`)?
    pub fn word_looks_wrong(&self, word: &str, from: Layout, to: Layout) -> bool {
        if skip_token(word, from) {
            return false;
        }
        let converted = convert(word, from, to);
        let (t, c) = (trim_punct(word), trim_punct(&converted));
        if t.is_empty() || c.is_empty() || !t.chars().any(|ch| from.is_letter(ch)) {
            return false;
        }
        let (ts, t_dict) = self.token_score(t, from);
        let (cs, _) = self.token_score(c, to);
        !t_dict && cs > ts
    }

    /// Drop leading words of `run` that look correctly typed, so that
    /// "hello world tbh fu,c" fixes only "tbh fu,c". Returns `None` if no
    /// word looks wrong.
    pub fn trim_correct_prefix(&self, run: &Run) -> Option<Run> {
        let chars: Vec<char> = run.original.chars().collect();
        let n = chars.len();
        let mut i = 0;
        while i < n {
            while i < n && chars[i].is_whitespace() {
                i += 1;
            }
            if i == n {
                break;
            }
            let start = i;
            while i < n && !chars[i].is_whitespace() {
                i += 1;
            }
            let word: String = chars[start..i].iter().collect();
            if self.word_looks_wrong(&word, run.from, run.to) {
                let original: String = chars[start..].iter().collect();
                return Some(Run {
                    len: n - start,
                    converted: convert(&original, run.from, run.to),
                    original,
                    from: run.from,
                    to: run.to,
                });
            }
        }
        None
    }
}

fn verdict(a: &Assessment) -> Verdict {
    let margin = a.converted_score - a.typed_score;
    if a.letters < 4 || margin <= 0.0 {
        return Verdict::Fine;
    }
    let dict_favours_conversion = a.converted_dict_hits > a.typed_dict_hits;
    if a.tokens >= 2 && a.typed_dict_hits == 0 && a.converted_dict_hits * 2 >= a.tokens && margin >= 2.0 {
        return Verdict::AutoFix;
    }
    if (dict_favours_conversion && margin >= 1.0) || (margin >= 2.5 && a.letters >= 6) {
        return Verdict::Suggest;
    }
    Verdict::Fine
}

/// Tokens we should not judge: URLs, e-mails, numbers, identifiers, and words
/// containing letters of another script (which are typed correctly by definition).
fn skip_token(t: &str, from: Layout) -> bool {
    if t.contains("://") || t.contains('@') || t.starts_with("www.") {
        return true;
    }
    if t.chars().any(|c| c.is_ascii_digit() || c == '_' || c == '\\') {
        return true;
    }
    match from {
        Layout::English => {
            let letters: Vec<char> = t.chars().filter(|c| c.is_ascii_alphabetic()).collect();
            // camelCase / iPhone / ACRONYM — deliberate capitalisation.
            let inner_upper = letters.iter().skip(1).any(|c| c.is_ascii_uppercase());
            inner_upper || t.chars().any(|c| is_hebrew_letter(c) || is_russian_letter(c))
        }
        _ => t.chars().any(|c| script_of(c).is_some_and(|l| l != from)),
    }
}

/// Strip sentence punctuation that legitimately surrounds words in both
/// languages.
fn trim_punct(t: &str) -> &str {
    t.trim_start_matches(['"', '(', '[', '\'']).trim_end_matches(['.', ',', '!', '?', ':', ';', '"', '\'', ')', ']'])
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::layout::{Pair, Profiles};

    /// Verdict with every pair enabled, so each case also exercises choosing
    /// between targets.
    fn v(text: &str) -> Verdict {
        verdict_with(text, Profiles::all()).0
    }

    fn verdict_with(text: &str, profiles: Profiles) -> (Verdict, Option<Layout>) {
        let d = Detector::new();
        let from = crate::layout::dominant_layout(text).unwrap();
        let Some(to) = d.choose_target(text, from, profiles) else {
            return (Verdict::Fine, None);
        };
        let a = d.assess(text, from, to);
        eprintln!("{text:?} {from}->{to} {a:?}");
        (a.verdict, Some(to))
    }

    #[test]
    fn detects_russian_typed_on_english() {
        for (typed, meant) in [
            ("ghbdtn rfr ltkf", "привет как дела"),
            ("cgfcb,j ,jkmijt", "спасибо большое"),
            ("z yt pyf. xnj crfpfnm", "я не знаю что сказать"),
        ] {
            let (verdict, to) = verdict_with(typed, Profiles::all());
            assert!(verdict >= Verdict::Suggest, "{typed}");
            assert_eq!(to, Some(Layout::Russian), "{typed}");
            assert_eq!(convert(typed, Layout::English, Layout::Russian), meant);
        }
    }

    #[test]
    fn detects_english_typed_on_russian() {
        let (verdict, to) = verdict_with("руддщ цщкдв рщц фку нщг", Profiles::all());
        assert!(verdict >= Verdict::Suggest);
        assert_eq!(to, Some(Layout::English));
    }

    #[test]
    fn hebrew_and_russian_both_ways() {
        let (verdict, to) = verdict_with("флгщ ьр шдщьлщ", Profiles::all()); // שלום מה שלומכם
        assert!(verdict >= Verdict::Suggest);
        assert_eq!(to, Some(Layout::Hebrew));
        let typed = convert("привет как дела", Layout::Russian, Layout::Hebrew);
        let (verdict, to) = verdict_with(&typed, Profiles::all());
        assert!(verdict >= Verdict::Suggest, "{typed}");
        assert_eq!(to, Some(Layout::Russian));
    }

    #[test]
    fn picks_the_right_target_for_english_keys() {
        // Same Latin source; Hebrew or Russian depending on what it spells.
        assert_eq!(verdict_with("tbh fu,c", Profiles::all()).1, Some(Layout::Hebrew));
        assert_eq!(verdict_with("ghbdtn vbh", Profiles::all()).1, Some(Layout::Russian));
    }

    #[test]
    fn disabled_pairs_are_ignored() {
        assert_eq!(verdict_with("руддщ цщкдв", Profiles::default()), (Verdict::Fine, None));
        let he_en = Profiles::of(&[Pair::HebrewEnglish]);
        assert_eq!(verdict_with("ghbdtn rfr ltkf", he_en).1, Some(Layout::Hebrew));
    }

    #[test]
    fn correct_russian_is_left_alone() {
        for s in ["привет как дела", "спасибо большое", "Я не знаю, что сказать.", "Москва — столица России"]
        {
            assert_eq!(v(s), Verdict::Fine, "{s}");
        }
    }

    #[test]
    fn detects_hebrew_typed_on_english() {
        assert!(v("tbh fu,c gfahu ctbdkh, napy cgcrh,") >= Verdict::Suggest);
        assert!(v("tbh fu,c") >= Verdict::Suggest);
        assert!(v("akuo kfukl") >= Verdict::Suggest); // שלום לכולם
        assert!(v("nv eurv") >= Verdict::Suggest); // מה קורה
    }

    #[test]
    fn detects_english_typed_on_hebrew() {
        assert!(v("שצ מם' 'רןאןמע ןמ יקנרק' ש דקמאקמבק ןמ קמעךןדי") >= Verdict::Suggest);
        assert!(v("שצ מם'") >= Verdict::Suggest);
        assert!(v("יקךךם 'םרךג") >= Verdict::Suggest); // hello world
        assert!(v("איןד ןד ש אקדא") >= Verdict::Suggest); // this is a test
    }

    #[test]
    fn strong_cases_are_autofix() {
        assert_eq!(v("tbh fu,c gfahu ctbdkh, napy cgcrh,"), Verdict::AutoFix);
        assert_eq!(v("שצ מם' 'רןאןמע ןמ יקנרק' ש דקמאקמבק ןמ קמעךןדי"), Verdict::AutoFix);
    }

    #[test]
    fn correct_text_is_left_alone() {
        for s in [
            "I am now writing a sentence in English",
            "hello world",
            "the quick brown fox jumps over the lazy dog",
            "Let's meet tomorrow at the office",
            "please review the pull request",
            "kubernetes deployment yaml",
            "lol brb",
            "Rust is fast",
            "Stripe webhook payload",
            "אני כותב עכשיו באנגלית משפט בעברית",
            "שלום לכולם מה שלומכם",
            "מחר בבוקר יש פגישה במשרד",
            "תודה רבה על העזרה",
            "נתראה בשבת",
            "ירושלים תל אביב חיפה",
            "צה\"ל ארה\"ב",
        ] {
            assert_eq!(v(s), Verdict::Fine, "{s}");
        }
    }

    #[test]
    fn ignores_urls_code_numbers() {
        for s in ["https://example.com/abc", "user@example.com", "iPhone GitHub", "x1 y2 z3", "fn main"] {
            assert!(v(s) < Verdict::AutoFix, "{s}");
        }
        assert_eq!(v("https://example.com/abc"), Verdict::Fine);
        assert_eq!(v("user@example.com"), Verdict::Fine);
    }

    #[test]
    fn trims_correct_prefix() {
        let d = Detector::new();
        let mut b = crate::TypingBuffer::default();
        for c in "hello world tbh fu,c ".chars() {
            b.apply(crate::KeyInput::Char(c));
        }
        let raw = b.fix_run(|_, _| Some(Layout::Hebrew)).unwrap();
        assert_eq!(raw.original, "hello world tbh fu,c ");
        let r = d.trim_correct_prefix(&raw).unwrap();
        assert_eq!(r.original, "tbh fu,c ");
        assert_eq!(r.converted, "אני כותב ");
        assert_eq!(r.len, 9);

        let mut ok = crate::TypingBuffer::default();
        for c in "all good here".chars() {
            ok.apply(crate::KeyInput::Char(c));
        }
        assert_eq!(d.trim_correct_prefix(&ok.fix_run(|_, _| Some(Layout::Hebrew)).unwrap()), None);
    }

    #[test]
    fn too_short_is_fine() {
        assert_eq!(v("tbh"), Verdict::Fine);
        assert_eq!(v("שצ"), Verdict::Fine);
    }
}
