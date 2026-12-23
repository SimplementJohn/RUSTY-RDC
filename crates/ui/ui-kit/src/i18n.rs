//! Two languages, chosen once from Windows. Texts stay next to the widget that shows them:
//! `tr("Connexion", "Connect")`.

use std::sync::OnceLock;

static FRENCH: OnceLock<bool> = OnceLock::new();

pub fn tr(french: &'static str, english: &'static str) -> &'static str {
    if is_french() { french } else { english }
}

/// For the few layouts that depend on the length of the texts.
pub fn is_french() -> bool {
    *FRENCH.get_or_init(win::locale::is_french)
}

/// Forces a language, for `--lang` and tests. Only the first call, before any [`tr`], counts.
pub fn set_french(french: bool) {
    let _ = FRENCH.set(french);
}
