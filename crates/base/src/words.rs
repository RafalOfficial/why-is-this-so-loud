//! Every text a person reads, in their language. The English text in the code is the key: `t!("Connect")`, `t!("about {} dB", 72)`.
//! Another language is a table in `assets/words`, one line per text: `English text = translated text`. What is missing there stays English.
//! While the pigeon looks after the ears, a second line `English text ~ pigeon = translated text` counts: it speaks of that one.
use std::{
    cell::Cell,
    collections::HashMap,
    fmt::Display,
    sync::{
        OnceLock,
        atomic::{AtomicUsize, Ordering},
    },
};

/// Code, name in its own language, table.
pub static LANGUAGES: &[(&str, &str, &str)] = &[
    ("en", "English", ""),
    ("pl", "Polski", include_str!("../../../assets/words/pl.txt")),
    ("de", "Deutsch", include_str!("../../../assets/words/de.txt")),
    ("es", "Español", include_str!("../../../assets/words/es.txt")),
    ("fr", "Français", include_str!("../../../assets/words/fr.txt")),
    ("pt", "Português", include_str!("../../../assets/words/pt.txt")),
    ("it", "Italiano", include_str!("../../../assets/words/it.txt")),
    ("nl", "Nederlands", include_str!("../../../assets/words/nl.txt")),
    ("cs", "Čeština", include_str!("../../../assets/words/cs.txt")),
    ("tr", "Türkçe", include_str!("../../../assets/words/tr.txt")),
    ("uk", "Українська", include_str!("../../../assets/words/uk.txt")),
    ("ru", "Русский", include_str!("../../../assets/words/ru.txt")),
    ("ja", "日本語", include_str!("../../../assets/words/ja.txt")),
    ("ko", "한국어", include_str!("../../../assets/words/ko.txt")),
    ("zh", "简体中文", include_str!("../../../assets/words/zh.txt")),
];

static NOW: AtomicUsize = AtomicUsize::new(0);
thread_local!(static PIGEON: Cell<bool> = const { Cell::new(false) });

type Words = HashMap<&'static str, &'static str>;
/// What a language says about the fox and everything else, and what it says differently about the pigeon.
#[derive(Default)]
struct Table {
    all: Words,
    pigeon: Words,
}
fn table(i: usize) -> &'static Table {
    static T: OnceLock<Vec<OnceLock<Table>>> = OnceLock::new();
    T.get_or_init(|| LANGUAGES.iter().map(|_| OnceLock::new()).collect())[i].get_or_init(|| {
        let mut t = Table::default();
        for (a, b) in LANGUAGES[i].2.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once(" = ")) {
            match a.trim().strip_suffix("~ pigeon") {
                Some(a) => t.pigeon.insert(a.trim(), b.trim()),
                None => t.all.insert(a.trim(), b.trim()),
            };
        }
        t
    })
}

/// From now on the pigeon looks after the ears, or the fox again. For the texts of this thread, and that is the one with the windows.
pub fn pigeon(yes: bool) {
    PIGEON.set(yes);
}
/// In here "the fox" is the fox, whoever is chosen.
pub fn literally<T>(f: impl FnOnce() -> T) -> T {
    let old = PIGEON.replace(false);
    let r = f();
    PIGEON.set(old);
    r
}
/// The English text for the pigeon. Firefox stays Firefox.
fn renamed(s: &'static str) -> &'static str {
    let is = |i: usize| !s[..i].ends_with(char::is_alphanumeric);
    if !s.match_indices("fox").any(|(i, _)| is(i)) {
        return s;
    }
    static T: std::sync::Mutex<Option<Words>> = std::sync::Mutex::new(None);
    T.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_default().entry(s).or_insert_with(|| {
        let (mut out, mut from) = (String::new(), 0);
        for (i, _) in s.match_indices("fox").filter(|(i, _)| is(*i)) {
            out += &s[from..i];
            out += "pigeon";
            from = i + 3;
        }
        String::leak(out + &s[from..])
    })
}

/// Picks a language by its code, for example `pl`. An unknown one means English.
/// `long` is for tests only: every text gets about 40 % longer, to see whether it still fits.
pub fn set(code: &str) {
    if code == "long" {
        return NOW.store(LONG, Ordering::Relaxed);
    }
    NOW.store(LANGUAGES.iter().position(|l| code.to_lowercase().starts_with(l.0)).unwrap_or(0), Ordering::Relaxed);
}
/// The one the person picked, or the one Windows shows its menus in.
pub fn pick(picked: Option<&str>) {
    set(picked.unwrap_or(&of_windows()));
}
/// Which one of [`LANGUAGES`] it is right now.
pub fn now() -> usize {
    NOW.load(Ordering::Relaxed).min(LANGUAGES.len() - 1)
}
/// The language Windows shows its menus in, as `pl-PL`.
pub fn of_windows() -> String {
    use windows::{Win32::Globalization::*, core::PWSTR};
    let (mut n, mut len, mut b) = (0, 512, [0u16; 512]);
    match unsafe { GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut n, Some(PWSTR(b.as_mut_ptr())), &mut len) } {
        Ok(()) => String::from_utf16_lossy(b.split(|c| *c == 0).next().unwrap_or_default()),
        Err(_) => "en-US".into(),
    }
}

const LONG: usize = usize::MAX;
fn long(s: &'static str) -> &'static str {
    static T: std::sync::Mutex<Option<HashMap<&'static str, &'static str>>> = std::sync::Mutex::new(None);
    let mut t = T.lock().unwrap_or_else(|e| e.into_inner());
    t.get_or_insert_default().entry(s).or_insert_with(|| {
        let grown: Vec<String> = s
            .split(' ')
            .map(|w| {
                let (body, end) = w.split_at(w.trim_end_matches(['.', ',', '?', '!', ':']).len());
                if body.contains('{') || body.len() < 3 { w.to_string() } else { format!("{body}{}{end}", body.chars().rev().take(body.chars().count() * 9 / 20).collect::<String>().to_lowercase()) }
            })
            .collect();
        String::leak(grown.join(" "))
    })
}

/// A number with the comma or the point of the language.
pub fn number(v: impl Display) -> String {
    let s = v.to_string();
    if matches!(LANGUAGES[now()].0, "en" | "ja" | "ko" | "zh") { s } else { s.replace('.', ",") }
}
/// Use the macro [`crate::t!`].
pub fn text(s: &'static str) -> &'static str {
    say(s, NOW.load(Ordering::Relaxed), PIGEON.get())
}
fn say(s: &'static str, language: usize, pigeon: bool) -> &'static str {
    let english = |s| if pigeon { renamed(s) } else { s };
    match language {
        0 => english(s),
        LONG => long(english(s)),
        i => {
            let t = table(i);
            t.pigeon.get(s).filter(|_| pigeon).or_else(|| t.all.get(s)).copied().unwrap_or_else(|| english(s))
        }
    }
}
/// Puts the values into the places marked `{}`, in order. A translation can change the order with `{1} … {0}`.
pub fn fill(s: &'static str, v: &[&dyn Display]) -> String {
    let (t, mut out, mut n) = (text(s), String::new(), 0);
    let mut rest = t;
    while let Some(a) = rest.find('{') {
        let Some(b) = rest[a..].find('}') else { break };
        out.push_str(&rest[..a]);
        let which = &rest[a + 1..a + b];
        let i = which.parse().unwrap_or(n);
        if let Some(x) = v.get(i) {
            out.push_str(&x.to_string());
        }
        n += 1;
        rest = &rest[a + b + 1..];
    }
    out + rest
}

/// A text a person reads. Without values it's a `&'static str`, with values a `String`.
#[macro_export]
macro_rules! t {
    ($s:literal) => { $crate::words::text($s) };
    ($s:literal, $($v:expr),+ $(,)?) => { $crate::words::fill($s, &[$(&$v as &dyn std::fmt::Display),+]) };
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn values_find_their_place() {
        assert_eq!(t!("about {} dB", 72), "about 72 dB");
        assert_eq!(fill("{1} by {0}", &[&"a", &"b"]), "b by a");
        assert_eq!(t!("Nothing to fill"), "Nothing to fill");
    }
    #[test]
    fn the_long_language_is_longer_and_keeps_its_places() {
        let a = long("Nothing gets louder than {} dB, not even with the volume keys.");
        assert!((72..110).contains(&a.len()) && a.contains(" {} "), "{} {a}", a.len());
    }
    #[test]
    fn windows_says_its_language_and_we_know_the_common_ones() {
        assert!(of_windows().len() >= 2, "{}", of_windows());
        let which = |c: &str| LANGUAGES.iter().position(|l| c.to_lowercase().starts_with(l.0)).unwrap_or(0);
        assert_eq!((which("pl-PL"), which("en-GB"), which("xx")), (1, 0, 0));
    }
    #[test]
    fn with_the_pigeon_nobody_speaks_of_the_fox() {
        assert_eq!(say("The fox moves", 0, true), "The pigeon moves");
        assert_eq!(say("The fox's week, with Firefox", 0, true), "The pigeon's week, with Firefox");
        assert_eq!((say("The fox moves", 0, false), say("Sunglasses", 0, true)), ("The fox moves", "Sunglasses"));
        // On this thread only, and not where it's about who there is to choose from.
        pigeon(true);
        assert_eq!((t!("No fox"), literally(|| t!("No fox")), t!("No fox")), ("No pigeon", "No fox", "No pigeon"));
        pigeon(false);
        let fox = |s: &str| s.match_indices("fox").any(|(i, _)| !s[..i].ends_with(char::is_alphanumeric));
        for (i, (code, ..)) in LANGUAGES.iter().enumerate().skip(1) {
            let (t, name) = (table(i), say("The fox", i, false).to_lowercase());
            for k in t.all.keys().filter(|k| fox(k)) {
                let is = t.pigeon.get(k).unwrap_or_else(|| panic!("{code} says nothing about the pigeon in: {k}"));
                assert!(!is.to_lowercase().contains(&name), "{code}: {is}");
            }
            assert!(t.pigeon.keys().all(|k| t.all.contains_key(k)), "{code}");
        }
    }
    #[test]
    fn every_table_can_be_read_and_keeps_its_places() {
        for (code, _, t) in LANGUAGES {
            for l in t.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
                let (a, b) = l.split_once(" = ").unwrap_or_else(|| panic!("{code}: {l}"));
                assert_eq!(a.matches('{').count(), b.matches('{').count(), "{code}: {l}");
            }
        }
    }
}
