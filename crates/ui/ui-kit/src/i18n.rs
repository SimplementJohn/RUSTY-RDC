//! The language of the texts. They stay next to the widget that shows them: `tr("Connexion", "Connect")`.

pub use win::i18n::{Language, choose, chosen, follow, followed, language, tr};

/// For the few layouts of `mstsc` that leave more room to longer texts: every language but English.
pub fn is_long() -> bool {
    language() != Language::English
}

/// With the decimal comma of the language.
pub fn decimal(number: String) -> String {
    if language() == Language::English {
        number
    } else {
        number.replace('.', ",")
    }
}

/// For tests and examples, whatever Windows speaks.
pub fn set_french(french: bool) {
    choose(Some(if french { Language::French } else { Language::English }));
}
