use windows::Win32::Globalization::GetUserDefaultUILanguage;

use crate::registry;

/// Whether Windows displays its interface in French.
pub fn is_french() -> bool {
    // SAFETY: no argument, no failure.
    is_french_id(unsafe { GetUserDefaultUILanguage() })
}

/// The low ten bits are the language, the others the country.
fn is_french_id(language: u16) -> bool {
    const LANG_FRENCH: u16 = 0x0C;
    language & 0x3FF == LANG_FRENCH
}

/// The shades of the accent colour that Windows uses on light and on dark surfaces, as 0xRRGGBB.
pub fn accent_shades() -> Option<(u32, u32)> {
    // Eight colours of four bytes, from the lightest: light 3, 2, 1, the accent, dark 1, 2, 3, and another one.
    let palette = registry::binary(
        r"Software\Microsoft\Windows\CurrentVersion\Explorer\Accent",
        "AccentPalette",
    )?;
    let shade = |index: usize| {
        let bytes = palette.get(index * 4..index * 4 + 3)?;
        Some(u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]))
    };
    Some((shade(4)?, shade(1)?))
}

/// Whether the user chose the dark app theme.
pub fn prefers_dark() -> bool {
    registry::dword(
        r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
        "AppsUseLightTheme",
    ) == Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_french_country_is_french() {
        assert!(is_french_id(0x040C)); // France
        assert!(is_french_id(0x0C0C)); // Canada
        assert!(!is_french_id(0x0409)); // English, United States
    }
}
