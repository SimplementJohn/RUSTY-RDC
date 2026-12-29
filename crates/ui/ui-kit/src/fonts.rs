//! The fonts of the interface: those of Windows, and elsewhere two that come with the program.

use gpui_kit::App;

/// For texts.
#[cfg(windows)]
pub const TEXT: &str = "Segoe UI";
/// It has the widths of Segoe UI, so that every text fits as it does on Windows.
#[cfg(not(windows))]
pub const TEXT: &str = "Selawik";

/// For terminals: every character as wide as the others.
#[cfg(windows)]
pub const MONO: &str = "Consolas";
#[cfg(not(windows))]
pub const MONO: &str = "Cascadia Mono";

/// The symbols of buttons, with the numbers they have in the font of Windows.
#[cfg(windows)]
pub const SYMBOLS: &str = "Segoe MDL2 Assets";
#[cfg(not(windows))]
pub const SYMBOLS: &str = "RustyRDCSymbols";

/// Before any window opens.
#[cfg(windows)]
pub fn load(_: &mut App) {}

/// Before any window opens.
#[cfg(not(windows))]
pub fn load(cx: &mut App) {
    use std::borrow::Cow;
    let fonts: [&[u8]; 6] = [
        include_bytes!("../assets/fonts/selawk.ttf"),
        include_bytes!("../assets/fonts/selawksb.ttf"),
        include_bytes!("../assets/fonts/selawkb.ttf"),
        include_bytes!("../assets/fonts/symbols.ttf"),
        include_bytes!("../assets/fonts/cascadia-mono.ttf"),
        include_bytes!("../assets/fonts/cascadia-mono-bold.ttf"),
    ];
    if let Err(error) = cx.text_system().add_fonts(fonts.map(Cow::Borrowed).into()) {
        log::error!("the fonts do not load: {error:#}");
    }
}
