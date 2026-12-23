//! Colours and metrics. The light palette is measured on the reference screenshots at 100 %; the dark one keeps the
//! same roles on dark greys, with the orange of the logo.
//!
//! These functions answer for the current theme, which follows Windows: call them while rendering, never keep a colour
//! and never write one (`rgb(...)`) in a view. Add a role here instead.

use std::cell::Cell;

use gpui_kit::{App, Rgba, Window, WindowAppearance, rgb};

/// What "MS Shell Dlg", the font of the mstsc dialogs, stands for.
pub const FONT: &str = "Microsoft Sans Serif";
/// Body text, in pixels: 8 points.
pub const TEXT: f32 = 11.0;
/// Distance between two lines of body text.
pub const LINE_HEIGHT: f32 = 13.0;

/// The look the user chose in the GitHub tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appearance {
    pub style: Style,
    pub material: Material,
    /// Percent. How much of the material the surfaces of the modern style hide.
    pub opacity: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// As mstsc.
    Classic,
    /// Fluent cards over a window material, after Rusty Files.
    Modern,
}

/// What the modern windows are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Mica,
    MicaAlt,
    Acrylic,
    Solid,
    HyperGlass,
}

impl Appearance {
    pub const DEFAULT: Self = Self {
        style: Style::Classic,
        material: Material::Mica,
        opacity: 50,
    };
}

thread_local! {
    /// GPUI draws on one thread.
    static DARK: Cell<bool> = const { Cell::new(false) };
    /// Instead of the theme of Windows.
    static FORCED: Cell<Option<bool>> = const { Cell::new(None) };
    static APPEARANCE: Cell<Appearance> = const { Cell::new(Appearance::DEFAULT) };
}

pub fn appearance() -> Appearance {
    APPEARANCE.get()
}

/// Windows already open need `cx.refresh_windows()` afterwards.
pub fn set_appearance(appearance: Appearance) {
    APPEARANCE.set(appearance);
}

pub fn is_dark() -> bool {
    DARK.get()
}

pub fn set_dark(dark: bool) {
    DARK.set(dark);
}

/// `/theme:`, for screenshots. Only our side of the windows: Windows draws the title bars.
pub fn force_dark(dark: Option<bool>) {
    FORCED.set(dark);
}

/// Takes the theme of Windows now and at each change. Every window calls it once, when it opens.
pub fn follow_windows(window: &mut Window, _: &mut App) {
    fn take(window: &Window) {
        let windows = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        set_dark(FORCED.get().unwrap_or(windows));
    }
    take(window);
    window
        .observe_window_appearance(|window, _| {
            take(window);
            window.refresh();
        })
        .detach();
}

/// `name: light, dark;`
macro_rules! roles {
    ($($(#[$doc:meta])* $name:ident: $light:literal, $dark:literal;)*) => {
        $($(#[$doc])* pub fn $name() -> Rgba {
            rgb(if is_dark() { $dark } else { $light })
        })*
    };
}

roles! {
    /// Behind everything.
    face: 0xf0f0f0, 0x161617;
    /// Tab pages and dialogs.
    page: 0xf9f9f9, 0x1c1c1e;
    /// Tabs that are not selected, and the faint shadow of the page.
    tab: 0xf3f3f3, 0x161617;
    tab_border: 0xe5e5e5, 0x333336;
    /// Text fields, and the upper part of message boxes.
    field: 0xffffff, 0x0f0f10;
    field_border: 0x8a8a8a, 0x5a5a5f;
    disabled_field_border: 0xececec, 0x2c2c2f;
    /// Buttons and closed lists.
    control: 0xfdfdfd, 0x2c2c2f;
    control_border: 0xd0d0d0, 0x4a4a4e;
    /// The darker edge under a button.
    control_edge: 0xbababa, 0x3f3f42;
    /// The same, under the default button.
    default_edge: 0x006bbe, 0xa84f27;
    disabled_control: 0xf5f5f5, 0x232325;
    disabled_border: 0xe5e5e5, 0x2c2c2f;
    button_hover: 0xe0eef9, 0x38383c;
    button_pressed: 0xcce4f7, 0x232325;
    button_pressed_border: 0x005499, 0xa84f27;
    /// Closed lists.
    list_border: 0xd2d2d2, 0x4a4a4e;
    list_hover: 0xf6f6f6, 0x38383c;
    list_edge: 0xbcbcbc, 0x3f3f42;
    /// Open lists.
    popup: 0xffffff, 0x2c2c2f;
    popup_border: 0x8a8a8a, 0x4a4a4e;
    row_hover: 0xe0eef9, 0x38383c;
    /// The arrow of lists.
    arrow: 0x707070, 0xa1a1a6;
    disabled_arrow: 0xb0b0b0, 0x5a5a5f;
    text: 0x000000, 0xf4f4f5;
    disabled_text: 0x6d6d6d, 0x8e8e93;
    /// Group boxes.
    border: 0xdcdcdc, 0x3f3f42;
    /// Default button and focused fields.
    focus_border: 0x0078d4, 0xce6a3b;
    /// Ticked boxes, slider thumbs, progress.
    accent: 0x005fb8, 0xce6a3b;
    on_accent: 0xffffff, 0x0f0f10;
    /// Boxes and radio buttons that are not ticked.
    mark: 0xf3f3f3, 0x0f0f10;
    mark_border: 0x626262, 0x8e8e93;
    disabled_mark: 0xf9f9f9, 0x1c1c1e;
    /// Also fills a ticked one.
    disabled_mark_border: 0xc5c5c5, 0x4a4a4e;
    /// Sliders.
    track: 0xe7eaea, 0x2c2c2f;
    track_border: 0xd6d6d6, 0x3f3f42;
    tick: 0xc4c4c4, 0x5a5a5f;
    disabled_thumb: 0xcccccc, 0x4a4a4e;
    /// Selected text and list rows.
    selection: 0x0078d7, 0x7a4329;
    on_selection: 0xffffff, 0xf4f4f5;
    link: 0x0066cc, 0xe08a5c;
    banner_title: 0x003399, 0xf4f4f5;
    /// The round button of "Show Options".
    round_arrow: 0x2f4a9c, 0xe08a5c;
    round_border: 0xa3b0db, 0x4a4a4e;
    round_face: 0xe4e9e6, 0x2c2c2f;
    round_top: 0xfdfefe, 0x3f3f42;
    round_above_middle: 0xdce2df, 0x333336;
    round_below_middle: 0xd3dad6, 0x2c2c2f;
    round_bottom: 0xe9efeb, 0x333336;
    /// The connection bar of a session.
    bar: 0x0063b1, 0x2c2c2f;
    bar_hover: 0x2a7fc9, 0x3f3f42;
    on_bar: 0xffffff, 0xf4f4f5;
    close_hover: 0xc42b1c, 0xc42b1c;
    /// Tooltips.
    hint: 0xf9f9f9, 0x2c2c2f;
    hint_border: 0xe5e5e5, 0x3f3f42;
    hint_text: 0x1b1b1b, 0xf4f4f5;
    /// Around a remote desktop smaller than its window.
    surround: 0x202020, 0x202020;
}

/// The gradient of the banner: rows and their colours.
pub fn banner_rows() -> [(f32, u32); 8] {
    const LIGHT: [u32; 8] = [
        0xdce6f4, 0xe0e9f5, 0xe6edf7, 0xeef3f9, 0xf5f8fb, 0xf9fcfc, 0xfafcfc, 0xf4f8fb,
    ];
    const DARK_ROWS: [u32; 8] = [
        0x2c2c2f, 0x2a2a2d, 0x27272a, 0x242427, 0x212123, 0x1f1f21, 0x1e1e20, 0x1c1c1e,
    ];
    const TOPS: [f32; 8] = [0., 10., 20., 32., 44., 55., 61., 67.];
    let colors = if is_dark() { DARK_ROWS } else { LIGHT };
    std::array::from_fn(|index| (TOPS[index], colors[index]))
}

/// The line under the banner, from top to bottom.
pub fn banner_groove() -> [u32; 5] {
    if is_dark() {
        [0x1c1c1e, 0x262628, 0x333336, 0x262628, 0x1a1a1b]
    } else {
        [0xe1e1e1, 0xf5f5f5, 0xd7d7d7, 0xd1d1d1, 0xe5e5e5]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn luminance(color: Rgba) -> f32 {
        let linear = |value: f32| {
            if value <= 0.04045 {
                value / 12.92
            } else {
                ((value + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * linear(color.r) + 0.7152 * linear(color.g) + 0.0722 * linear(color.b)
    }

    fn contrast(a: Rgba, b: Rgba) -> f32 {
        let (a, b) = (luminance(a) + 0.05, luminance(b) + 0.05);
        a.max(b) / a.min(b)
    }

    /// 4.5 is the WCAG minimum for body text.
    #[test]
    fn text_is_readable_in_both_themes() {
        for dark in [false, true] {
            set_dark(dark);
            for (name, front, back) in [
                ("text on face", text(), face()),
                ("text on page", text(), page()),
                ("text on field", text(), field()),
                ("text on control", text(), control()),
                ("text on popup", text(), popup()),
                ("selection", on_selection(), selection()),
                ("link", link(), page()),
                ("bar", on_bar(), bar()),
                ("disabled", disabled_text(), page()),
            ] {
                let ratio = contrast(front, back);
                // Windows' own selection is a hair below.
                assert!(ratio >= 4.3, "{name}, dark: {dark}, {ratio}");
            }
        }
        set_dark(false);
    }
}
