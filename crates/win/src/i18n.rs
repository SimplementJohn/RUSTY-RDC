//! The language of the texts. French and English stay next to the widget that shows them: `tr("Connexion", "Connect")`.
//! The others are in `languages/`, one file each, found by the English text.

use std::{
    collections::HashMap,
    sync::{
        OnceLock,
        atomic::{AtomicU8, Ordering},
    },
};

#[cfg(windows)]
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Language {
    English,
    French,
    German,
    Spanish,
    Italian,
    Dutch,
    Polish,
    Portuguese,
    Korean,
}

struct About {
    language: Language,
    /// For `/lang` and the saved choice.
    code: &'static str,
    /// As its speakers write it.
    name: &'static str,
    /// What Windows calls it, whatever the country.
    #[cfg_attr(not(windows), expect(dead_code))]
    primary: u16,
    /// Lines of an English text, a tab, and its translation. `\n` stands for a new line.
    texts: &'static str,
}

const fn about(language: Language, code: &'static str, name: &'static str, primary: u16, texts: &'static str) -> About {
    About {
        language,
        code,
        name,
        primary,
        texts,
    }
}

/// In the order of the enumeration, which is the one of the list the user sees.
static KNOWN: [About; 9] = [
    about(Language::English, "en", "English", 0x09, ""),
    about(Language::French, "fr", "Français", 0x0C, ""),
    about(
        Language::German,
        "de",
        "Deutsch",
        0x07,
        include_str!("../languages/de.tsv"),
    ),
    about(
        Language::Spanish,
        "es",
        "Español",
        0x0A,
        include_str!("../languages/es.tsv"),
    ),
    about(
        Language::Italian,
        "it",
        "Italiano",
        0x10,
        include_str!("../languages/it.tsv"),
    ),
    about(
        Language::Dutch,
        "nl",
        "Nederlands",
        0x13,
        include_str!("../languages/nl.tsv"),
    ),
    about(
        Language::Polish,
        "pl",
        "Polski",
        0x15,
        include_str!("../languages/pl.tsv"),
    ),
    about(
        Language::Portuguese,
        "pt",
        "Português (Brasil)",
        0x16,
        include_str!("../languages/pt.tsv"),
    ),
    about(
        Language::Korean,
        "ko",
        "한국어",
        0x12,
        include_str!("../languages/ko.tsv"),
    ),
];

type Texts = HashMap<String, String>;

/// What the user chose, as a place in [`KNOWN`]. Otherwise the language of Windows.
static CHOSEN: AtomicU8 = AtomicU8::new(FOLLOWS_WINDOWS);
const FOLLOWS_WINDOWS: u8 = u8::MAX;
static HOST: AtomicU8 = AtomicU8::new(FOLLOWS_WINDOWS);

impl Language {
    pub fn all() -> impl Iterator<Item = Self> {
        KNOWN.iter().map(|about| about.language)
    }

    pub fn from_code(code: &str) -> Option<Self> {
        // The Korean locale is also commonly supplied as a regional tag.
        if code.eq_ignore_ascii_case("ko-KR") || code.eq_ignore_ascii_case("ko_KR") {
            return Some(Self::Korean);
        }
        let known = KNOWN.iter().find(|about| about.code.eq_ignore_ascii_case(code))?;
        Some(known.language)
    }

    pub fn code(self) -> &'static str {
        KNOWN[self as usize].code
    }

    pub fn name(self) -> &'static str {
        KNOWN[self as usize].name
    }

    /// The translations from English. Empty for the two languages of the code.
    pub fn texts(self) -> &'static HashMap<String, String> {
        static TEXTS: [OnceLock<Texts>; KNOWN.len()] = [const { OnceLock::new() }; KNOWN.len()];
        TEXTS[self as usize].get_or_init(|| read(KNOWN[self as usize].texts))
    }
}

fn read(file: &str) -> Texts {
    let text = |part: &str| part.replace("\\n", "\n");
    file.lines()
        .filter_map(|line| line.split_once('\t'))
        .map(|(english, translation)| (text(english), text(translation)))
        .collect()
}

/// English when nothing is closer.
pub fn of_windows() -> Language {
    static LANGUAGE: OnceLock<Language> = OnceLock::new();
    *LANGUAGE.get_or_init(of_system)
}

#[cfg(windows)]
fn of_system() -> Language {
    // SAFETY: no argument, no failure.
    from_id(unsafe { GetUserDefaultUILanguage() })
}

/// The low ten bits are the language, the others the country.
#[cfg(windows)]
fn from_id(id: u16) -> Language {
    let known = KNOWN.iter().find(|about| about.primary == id & 0x3FF);
    known.map_or(Language::English, |about| about.language)
}

/// Of the variables every program gets: `fr_FR.UTF-8`.
#[cfg(target_os = "linux")]
fn of_system() -> Language {
    let given = |name: &str| std::env::var(name).ok().filter(|value| !value.is_empty());
    // A list, by preference, that only counts with another language than C.
    let locale = given("LC_ALL")
        .or_else(|| given("LC_MESSAGES"))
        .or_else(|| given("LANG"));
    let locale = locale.unwrap_or_default();
    let list = given("LANGUAGE").filter(|_| !matches!(locale.as_str(), "" | "C" | "POSIX"));
    let codes = list.as_deref().unwrap_or(&locale).split(':');
    codes
        .filter_map(|code| Language::from_code(code.split(['_', '.', '@']).next()?))
        .next()
        .unwrap_or(Language::English)
}

/// The language of Rusty Files, for its add-on: in place of the one of Windows.
pub fn follow(language: Language) {
    HOST.store(language as u8, Ordering::Relaxed);
}

/// What the texts follow while the user has chosen nothing.
pub fn followed() -> Language {
    let host = KNOWN.get(usize::from(HOST.load(Ordering::Relaxed)));
    host.map_or_else(of_windows, |about| about.language)
}

/// `None` follows Windows.
pub fn chosen() -> Option<Language> {
    let chosen = CHOSEN.load(Ordering::Relaxed);
    KNOWN.get(usize::from(chosen)).map(|about| about.language)
}

/// Counts from the next text on: redraw the windows.
pub fn choose(language: Option<Language>) {
    CHOSEN.store(
        language.map_or(FOLLOWS_WINDOWS, |language| language as u8),
        Ordering::Relaxed,
    );
}

pub fn language() -> Language {
    chosen().unwrap_or_else(followed)
}

pub fn tr(french: &'static str, english: &'static str) -> &'static str {
    match language() {
        Language::English => english,
        Language::French => french,
        other => other.texts().get(english).map_or(english, String::as_str),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn every_country_gets_its_language() {
        for (id, language) in [
            (0x040C, Language::French),
            (0x0C0C, Language::French),
            (0x0409, Language::English),
            (0x0C07, Language::German),
            (0x080A, Language::Spanish),
            (0x0816, Language::Portuguese),
            (0x0412, Language::Korean),
            // Japanese.
            (0x0411, Language::English),
        ] {
            assert_eq!(from_id(id), language, "{id:x}");
        }
    }

    #[test]
    fn korean_is_registered_and_has_translations() {
        let korean = Language::from_code("ko").unwrap();
        assert_eq!(korean, Language::Korean);
        assert_eq!(Language::from_code("ko-KR"), Some(Language::Korean));
        assert_eq!(Language::from_code("KO_kr"), Some(Language::Korean));
        assert_eq!(korean.name(), "한국어");
        assert_eq!(korean.texts()["Connect"], "연결");
        assert_eq!(korean.texts()["by"], "×");
        assert_eq!(korean.texts()["Connecting to: {host}"], "연결 중: {host}");
    }

    #[test]
    fn the_table_is_in_the_order_of_the_languages() {
        for (index, language) in Language::all().enumerate() {
            assert_eq!(language as usize, index);
            assert_eq!(Language::from_code(language.code()), Some(language));
        }
    }
}
