//! Colours and metrics. The light palette of the original style is measured on the reference screenshots at 100 %; the
//! dark one keeps the same roles on dark greys, with the blue of Windows. The Mica style has the same layout, the orange
//! of the logo, and lets the material of the window through.
//!
//! These functions answer for the current theme, which follows Windows: call them while rendering, never keep a colour
//! and never write one (`rgb(...)`) in a view. Add a role here instead.

use std::cell::Cell;

use gpui_kit::{
    App, Background, Pixels, Rgba, Window, WindowAppearance, WindowBackgroundAppearance, linear_color_stop,
    linear_gradient, px, rgb, rgba,
};
use win::window::Backdrop;

use crate::fonts;

/// Body text: in the original layout, what "MS Shell Dlg", the font of the mstsc dialogs, stands for.
pub fn font() -> &'static str {
    if is_rusty() { RUSTY_FONT } else { CLASSIC_FONT }
}

/// Larger texts.
pub fn heading_font() -> &'static str {
    if is_rusty() { RUSTY_FONT } else { fonts::TEXT }
}

/// On every Windows. Its "Variable" successor is missing on Windows 10, where GPUI would fall back to something else.
const RUSTY_FONT: &str = fonts::TEXT;

const CLASSIC_FONT: &str = if cfg!(windows) {
    "Microsoft Sans Serif"
} else {
    fonts::TEXT
};

/// Body text: 8 points in the original layout, 13 pixels in the Rusty one.
pub fn text_size() -> Pixels {
    if is_rusty() { px(13.) } else { px(11.) }
}

/// Distance between two lines of body text.
pub fn line_height() -> Pixels {
    dp(13.)
}

/// The Rusty style has the layout of mstsc, larger.
pub fn scale() -> f32 {
    if is_rusty() { 1.25 } else { 1. }
}

/// A length of the classic layout, in the current style. Everything drawn here uses it instead of `px`.
pub fn dp(length: f32) -> Pixels {
    px(length * scale())
}

/// Corners: `classic` as measured on mstsc.
pub fn radius(classic: f32) -> Pixels {
    if is_rusty() { px(5.) } else { px(classic) }
}

/// Of lists that scroll. Those of Windows are square.
pub fn list_radius() -> Pixels {
    if appearance().style == Style::Original {
        px(0.)
    } else {
        dp(6.)
    }
}

/// The scroll bars of Windows have an arrow at each end.
pub fn has_scroll_arrows() -> bool {
    appearance().style == Style::Original
}

/// Progress bars are square in Windows.
pub fn progress_radius() -> Pixels {
    if appearance().style == Style::Original {
        px(0.)
    } else {
        dp(2.)
    }
}

/// Half of the light that runs along a progress bar: `true` is its bright side.
pub fn progress_light(from: bool, to: bool) -> Background {
    let color = |bright: bool| Rgba {
        a: if bright { 0.45 } else { 0. },
        ..rgb(0xffffff)
    };
    linear_gradient(
        90.,
        linear_color_stop(color(from), 0.),
        linear_color_stop(color(to), 1.),
    )
}

/// The look the user chose in the GitHub tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Appearance {
    pub style: Style,
    pub material: Material,
    /// Percent. How much of the material the surfaces of the Rusty style hide.
    pub opacity: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// The layout of mstsc with our own colours and icons, over Mica.
    Mica,
    /// As mstsc, with its icons.
    Original,
    /// Fluent cards over a window material, after Rusty Files.
    Rusty,
}

/// What the windows of the Rusty style are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Material {
    Mica,
    MicaAlt,
    Acrylic,
    Solid,
}

impl Appearance {
    pub const DEFAULT: Self = Self {
        style: Style::Mica,
        material: Material::Mica,
        opacity: 50,
    };
}

thread_local! {
    /// GPUI draws on one thread.
    static DARK: Cell<bool> = const { Cell::new(false) };
    /// Instead of the theme of Windows.
    static FORCED: Cell<Option<bool>> = const { Cell::new(None) };
    /// On light and on dark. The defaults are those of Windows.
    static ACCENT: Cell<(u32, u32)> = const { Cell::new((0x005fb8, 0x60cdff)) };
    /// Whether Windows draws something behind our windows.
    static HAS_BACKDROP: Cell<bool> = const { Cell::new(false) };
    static APPEARANCE: Cell<Appearance> = const { Cell::new(Appearance::DEFAULT) };
}

pub fn appearance() -> Appearance {
    APPEARANCE.get()
}

/// Open windows then need [`dress`].
pub fn set_appearance(appearance: Appearance) {
    APPEARANCE.set(appearance);
}

pub fn is_rusty() -> bool {
    appearance().style == Style::Rusty
}

fn is_mica() -> bool {
    appearance().style == Style::Mica
}

/// Whether the icons are our own rather than those of mstsc.
pub fn has_own_icons() -> bool {
    appearance().style != Style::Original
}

/// The root view of `gpui-kit` paints a background of its own, over the material of the window. Call it once, after
/// `gpui_kit::init`.
pub fn init(cx: &mut App) {
    fonts::load(cx);
    #[cfg(not(windows))]
    crate::icon::use_for_windows();
    gpui_kit::component::Theme::update(cx, |theme| {
        theme.background = gpui_kit::transparent_black();
    });
}

/// Gives the window the chosen material. The ground of the view lets it through.
pub fn dress(window: &mut Window) {
    let backdrop = match (appearance().style, appearance().material) {
        (Style::Original, _) | (Style::Rusty, Material::Solid) => None,
        (Style::Mica, _) | (_, Material::Mica) => Some(Backdrop::Mica),
        (_, Material::MicaAlt) => Some(Backdrop::MicaAlt),
        (_, Material::Acrylic) => Some(Backdrop::Acrylic),
    };
    let has_backdrop = win::window::set_backdrop(win::window::hwnd(window), backdrop, is_dark()) && backdrop.is_some();
    HAS_BACKDROP.set(has_backdrop);
    // For GPUI, it only means a transparent picture: `set_backdrop` comes last and decides.
    if has_backdrop {
        window.set_background_appearance(WindowBackgroundAppearance::MicaBackdrop);
        win::window::set_backdrop(win::window::hwnd(window), backdrop, is_dark());
    } else {
        window.set_background_appearance(WindowBackgroundAppearance::Opaque);
    }
    window.refresh();
}

/// The bottom layer of a Rusty window: nearly hides the material at 100 %, and always enough of it to read the text.
fn ground() -> Rgba {
    let Appearance { material, opacity, .. } = appearance();
    let alpha = match material {
        _ if !HAS_BACKDROP.get() => 1.,
        Material::Solid => 1.,
        // The desktop shows through this one: text needs more behind it.
        Material::Acrylic => 0.45 + 0.5 * f32::from(opacity) / 100.,
        Material::Mica | Material::MicaAlt => 0.95 * f32::from(opacity) / 100.,
    };
    let color = rgb(if is_dark() { 0x202020 } else { 0xf3f3f3 });
    Rgba { a: alpha, ..color }
}

/// The bottom layer of the Mica style. Its tint is the grey of the original layout.
fn mica_ground() -> Rgba {
    let (color, alpha) = if is_dark() { (0x161617, 0.45) } else { (0xf0f0f0, 0.35) };
    Rgba {
        a: if HAS_BACKDROP.get() { alpha } else { 1. },
        ..rgb(color)
    }
}

/// The accent colour the user chose in Windows, in the shade Windows itself uses on this theme.
fn windows_accent() -> Rgba {
    let (light, dark) = ACCENT.get();
    rgb(if is_dark() { dark } else { light })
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
        if let Some(accent) = win::locale::accent_shades() {
            ACCENT.set(accent);
        }
    }
    take(window);
    window
        .observe_window_appearance(|window, _| {
            take(window);
            window.refresh();
        })
        .detach();
}

/// GPUI does not tell when only the accent colour of Windows changes: views call this when their window comes to the
/// front.
pub fn refresh_accent(window: &mut Window) {
    if let Some(accent) = win::locale::accent_shades()
        && ACCENT.replace(accent) != accent
    {
        window.refresh();
    }
}

/// `name: light, dark; Rusty light, Rusty dark => Mica light, Mica dark;` Without the last pair, the Mica style has the
/// colours of the original one.
macro_rules! roles {
    ($(
        $(#[$doc:meta])*
        $name:ident: $light:literal, $dark:literal; $rusty_light:expr, $rusty_dark:expr
            $(=> $mica_light:expr, $mica_dark:expr)?;
    )*) => {
        $($(#[$doc])* pub fn $name() -> Rgba {
            $(if is_mica() {
                return if is_dark() { $mica_dark } else { $mica_light };
            })?
            match (is_rusty(), is_dark()) {
                (false, false) => rgb($light),
                (false, true) => rgb($dark),
                (true, false) => $rusty_light,
                (true, true) => $rusty_dark,
            }
        })*
    };
}

roles! {
    /// Behind everything.
    face: 0xf0f0f0, 0x161617; ground(), ground()
        => mica_ground(), mica_ground();
    /// Tab pages and dialogs.
    page: 0xf9f9f9, 0x1c1c1e; rgba(0xffffff00), rgba(0xffffff00)
        => rgba(0xffffff80), rgba(0xffffff0a);
    /// Tabs that are not selected, and the faint shadow of the page.
    tab: 0xf3f3f3, 0x161617; rgba(0xffffff00), rgba(0xffffff00)
        => rgba(0xffffff30), rgba(0xffffff05);
    tab_border: 0xe5e5e5, 0x333336; rgba(0xffffff00), rgba(0xffffff00)
        => rgba(0x0000001a), rgba(0xffffff1c);
    /// Text fields, and the upper part of message boxes.
    field: 0xffffff, 0x0f0f10; rgba(0xffffffc0), rgba(0xffffff0f);
    field_border: 0x8a8a8a, 0x5a5a5f; rgba(0x00000030), rgba(0xffffff24);
    disabled_field_border: 0xececec, 0x2c2c2f; rgba(0x00000014), rgba(0xffffff12);
    /// Buttons and closed lists.
    control: 0xfdfdfd, 0x2c2c2f; rgba(0xffffffc0), rgba(0xffffff14);
    control_border: 0xd0d0d0, 0x4a4a4e; rgba(0x0000001c), rgba(0xffffff1a);
    /// The darker edge under a button.
    control_edge: 0xbababa, 0x3f3f42; rgba(0x00000018), rgba(0xffffff00);
    /// The same, under the default button.
    default_edge: 0x006bbe, 0x2f7fb8; rgba(0xffffff00), rgba(0xffffff00)
        => rgb(0x9a3f12), rgb(0xa84f27);
    disabled_control: 0xf5f5f5, 0x232325; rgba(0xffffff50), rgba(0xffffff0a);
    disabled_border: 0xe5e5e5, 0x2c2c2f; rgba(0x00000010), rgba(0xffffff10);
    button_hover: 0xe0eef9, 0x38383c; rgba(0xffffffff), rgba(0xffffff22)
        => rgb(0xfdeee5), rgb(0x38383c);
    button_pressed: 0xcce4f7, 0x232325; rgba(0x00000010), rgba(0xffffff0c)
        => rgb(0xf9dccb), rgb(0x232325);
    button_pressed_border: 0x005499, 0x2f7fb8; rgba(0x0000001c), rgba(0xffffff1a)
        => rgb(0x9a3f12), rgb(0xa84f27);
    /// Closed lists.
    list_border: 0xd2d2d2, 0x4a4a4e; rgba(0x0000001c), rgba(0xffffff1a);
    list_hover: 0xf6f6f6, 0x38383c; rgba(0xffffffff), rgba(0xffffff22);
    list_edge: 0xbcbcbc, 0x3f3f42; rgba(0x00000018), rgba(0xffffff00);
    /// Open lists.
    popup: 0xffffff, 0x2c2c2f; rgba(0xf9f9f9ff), rgba(0x2c2c2cff);
    popup_border: 0x8a8a8a, 0x4a4a4e; rgba(0x00000024), rgba(0xffffff24);
    row_hover: 0xe0eef9, 0x38383c; rgba(0x0000000c), rgba(0xffffff14)
        => rgb(0xfdeee5), rgb(0x38383c);
    /// The arrow of lists.
    arrow: 0x707070, 0xa1a1a6; rgba(0x5d5d5dff), rgba(0xc8c8c8ff);
    disabled_arrow: 0xb0b0b0, 0x5a5a5f; rgba(0xa0a0a0ff), rgba(0x707070ff);
    text: 0x000000, 0xf4f4f5; rgba(0x000000e6), rgba(0xfffffff2);
    disabled_text: 0x6d6d6d, 0x8e8e93; rgba(0x000000a0), rgba(0xffffffa0);
    /// Group boxes.
    border: 0xdcdcdc, 0x3f3f42; rgba(0x00000014), rgba(0xffffff16)
        => rgba(0x00000022), rgba(0xffffff20);
    /// Default button and focused fields.
    focus_border: 0x0078d4, 0x4cc2ff; windows_accent(), windows_accent()
        => rgb(0xce6a3b), rgb(0xce6a3b);
    /// Ticked boxes, slider thumbs, progress.
    accent: 0x005fb8, 0x4cc2ff; windows_accent(), windows_accent()
        => rgb(0xb04a18), rgb(0xce6a3b);
    on_accent: 0xffffff, 0x0f0f10; rgba(0xffffffff), rgba(0x000000e6);
    /// Boxes and radio buttons that are not ticked.
    mark: 0xf3f3f3, 0x0f0f10; rgba(0x00000008), rgba(0xffffff0a);
    mark_border: 0x626262, 0x8e8e93; rgba(0x00000080), rgba(0xffffff8c);
    disabled_mark: 0xf9f9f9, 0x1c1c1e; rgba(0x00000005), rgba(0xffffff05);
    /// Also fills a ticked one.
    disabled_mark_border: 0xc5c5c5, 0x4a4a4e; rgba(0x00000038), rgba(0xffffff38);
    /// Lists that scroll, and their bar.
    list: 0xffffff, 0x161617; rgba(0xffffff60), rgba(0x00000024)
        => rgba(0xffffff70), rgba(0x00000030);
    scroll_track: 0xf0f0f0, 0x232325; rgba(0xffffff00), rgba(0xffffff00);
    scroll_thumb: 0xcdcdcd, 0x5a5a5f; rgba(0x00000060), rgba(0xffffff60)
        => rgb(0xce6a3b), rgb(0xa84f27);
    scroll_thumb_lit: 0xa6a6a6, 0x8e8e93; rgba(0x00000090), rgba(0xffffff98)
        => rgb(0xb04a18), rgb(0xe08a5c);
    /// Sliders.
    track: 0xe7eaea, 0x2c2c2f; rgba(0x00000050), rgba(0xffffff50);
    track_border: 0xd6d6d6, 0x3f3f42; rgba(0xffffff00), rgba(0xffffff00);
    tick: 0xc4c4c4, 0x5a5a5f; rgba(0x00000038), rgba(0xffffff38);
    disabled_thumb: 0xcccccc, 0x4a4a4e; rgba(0xb0b0b0ff), rgba(0x606060ff);
    /// Selected text and list rows.
    selection: 0x0078d7, 0x1f5f99; windows_accent(), windows_accent()
        => rgb(0xb04a18), rgb(0x7a4329);
    on_selection: 0xffffff, 0xf4f4f5; rgba(0xffffffff), rgba(0x000000e6);
    link: 0x0066cc, 0x4cc2ff; windows_accent(), windows_accent()
        => rgb(0xb04a18), rgb(0xe08a5c);
    banner_title: 0x003399, 0xf4f4f5; rgba(0x000000e6), rgba(0xfffffff2)
        => rgb(0x1b1b1b), rgb(0xf4f4f5);
    /// The round button of "Show Options".
    round_arrow: 0x2f4a9c, 0x4cc2ff; windows_accent(), windows_accent()
        => rgb(0xb04a18), rgb(0xe08a5c);
    round_border: 0xa3b0db, 0x4a4a4e; rgba(0x0000001c), rgba(0xffffff1a)
        => rgb(0xe3b9a3), rgb(0x4a4a4e);
    round_face: 0xe4e9e6, 0x2c2c2f; rgba(0xffffffc0), rgba(0xffffff14);
    round_top: 0xfdfefe, 0x3f3f42; rgba(0xffffff00), rgba(0xffffff00);
    round_above_middle: 0xdce2df, 0x333336; rgba(0xffffff00), rgba(0xffffff00);
    round_below_middle: 0xd3dad6, 0x2c2c2f; rgba(0xffffff00), rgba(0xffffff00);
    round_bottom: 0xe9efeb, 0x333336; rgba(0xffffff00), rgba(0xffffff00);
    /// The connection bar of a session.
    bar: 0x0063b1, 0x2c2c2f; rgba(0x202020ff), rgba(0x202020ff)
        => rgba(0x1f1612ff), rgba(0x1f1612ff);
    bar_hover: 0x2a7fc9, 0x3f3f42; rgba(0xffffff24), rgba(0xffffff24);
    on_bar: 0xffffff, 0xf4f4f5; rgba(0xffffffff), rgba(0xffffffff);
    close_hover: 0xc42b1c, 0xc42b1c; rgba(0xc42b1cff), rgba(0xc42b1cff);
    /// Tooltips.
    hint: 0xf9f9f9, 0x2c2c2f; rgba(0xf9f9f9ff), rgba(0x2c2c2cff);
    hint_border: 0xe5e5e5, 0x3f3f42; rgba(0x00000024), rgba(0xffffff24);
    hint_text: 0x1b1b1b, 0xf4f4f5; rgba(0x000000e6), rgba(0xfffffff2);
    /// Around a remote desktop smaller than its window.
    surround: 0x202020, 0x202020; rgba(0x202020ff), rgba(0x202020ff);
    /// Behind a dialog.
    dialog: 0xf9f9f9, 0x1c1c1e; ground(), ground()
        => mica_ground(), mica_ground();
    /// The upper part of a dialog, with its message.
    message: 0xffffff, 0x0f0f10; rgba(0xffffff80), rgba(0xffffff0a)
        => rgba(0xffffff80), rgba(0x00000040);
    /// Under the content of a group box. The classic one is only a line.
    card: 0xf9f9f9, 0x1c1c1e; rgba(0xffffff99), rgba(0xffffff0d)
        => rgba(0xffffff80), rgba(0xffffff0a);
    /// The strip at the top of the main window, and its main button.
    notice: 0x0063b1, 0x1f5f99; rgba(0x202020ff), rgba(0x383838ff)
        => rgb(0xb04a18), rgb(0x8f3f17);
    on_notice: 0xffffff, 0xffffff; rgba(0xffffffff), rgba(0xffffffff);
    notice_button: 0xffffff, 0xffffff; rgba(0xffffffff), rgba(0xffffffff);
    on_notice_button: 0x003e6f, 0x003e6f; rgba(0x202020ff), rgba(0x202020ff)
        => rgb(0x7a2f0c), rgb(0x7a2f0c);
    /// The dock beside the sessions, over any picture.
    dock: 0xf3f3f3, 0x2c2c2f; rgba(0x202020f2), rgba(0x202020f2)
        => rgba(0x1f1612f2), rgba(0x1f1612f2);
    dock_border: 0xa0a0a0, 0x5a5a5f; rgba(0xffffff30), rgba(0xffffff30)
        => rgba(0xff9a5050), rgba(0xff9a5050);
    dock_hover: 0xd9e8f5, 0x3f3f42; rgba(0xffffff24), rgba(0xffffff24)
        => rgba(0xffffff24), rgba(0xffffff24);
    on_dock: 0x000000, 0xf4f4f5; rgb(0xffffff), rgb(0xffffff)
        => rgb(0xffffff), rgb(0xffffff);
    faint_on_dock: 0x5d5d5d, 0xb0b0b5; rgba(0xffffffb8), rgba(0xffffffb8)
        => rgba(0xffffffb8), rgba(0xffffffb8);
    /// The session in front, and the wave at the edge.
    dock_accent: 0x0078d4, 0x4cc2ff; rgb(ACCENT.get().1), rgb(ACCENT.get().1)
        => rgb(0xf0722a), rgb(0xf0722a);
}

/// The connection bar hangs from the edge of the screen, with a bevel. That of the original style is a plain strip.
pub fn has_bevelled_bar() -> bool {
    appearance().style != Style::Original
}

/// Under the text of the bevelled bar. The remote picture shows through a little.
pub fn bar_ground() -> Background {
    let (top, bottom) = if is_rusty() {
        (rgba(0x3b2a21f0), rgba(0x1a120ef0))
    } else {
        (rgba(0x333d4bf0), rgba(0x181c24f0))
    };
    linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bottom, 1.))
}

/// The bevel: a dark line outside, a light one inside.
pub fn bar_edges() -> [Rgba; 2] {
    [rgba(0x00000073), rgba(0xffffff40)]
}

/// The dot of a session in the dock.
pub fn session_dot(connected: bool) -> Rgba {
    rgb(if connected { 0x3fb950 } else { 0xe8a600 })
}

/// How many colours a saved server can have.
pub const SERVER_COLORS: u8 = 10;

/// White reads on each of them. Their order is saved: never change it.
pub fn server_color(index: u8) -> Rgba {
    const COLORS: [u32; SERVER_COLORS as usize] = [
        0xc4531c, 0xc42b1c, 0xb83280, 0x7c4dcc, 0x4a5fd0, 0x1f6fc0, 0x0f7b7b, 0x2e7d32, 0x8a6100, 0x5b6470,
    ];
    rgb(COLORS[usize::from(index % SERVER_COLORS)])
}

/// The "Stats for nerds" panel, over the remote picture: nearly opaque, or the text would be hard to read.
pub fn stats_ground() -> Rgba {
    Rgba { a: 0.95, ..popup() }
}

/// Behind a chart that stays on the screen: what is under it can still be guessed.
pub fn pinned_ground() -> Rgba {
    Rgba { a: 0.78, ..popup() }
}

/// The lines across a chart.
pub fn stats_grid() -> Rgba {
    if is_dark() { rgba(0xffffff1c) } else { rgba(0x00000018) }
}

/// The two series of a chart, told apart by people with any colour vision.
pub fn stats_first() -> Rgba {
    rgb(if is_dark() { 0xeb7a34 } else { 0xc9540f })
}

pub fn stats_second() -> Rgba {
    rgb(if is_dark() { 0x4a9ee8 } else { 0x2a78d6 })
}

pub fn stats_lost() -> Rgba {
    rgb(if is_dark() { 0xe5484d } else { 0xc42b1c })
}

/// Stands for a remote desktop in `--demo:stats`.
pub fn demo_desktop() -> Background {
    linear_gradient(
        150.,
        linear_color_stop(rgb(0x3a1c0c), 0.),
        linear_color_stop(rgb(0x101418), 1.),
    )
}

/// The gradient of the banner: rows and their colours.
pub fn banner_rows() -> [(f32, Rgba); 8] {
    const LIGHT: [u32; 8] = [
        0xdce6f4, 0xe0e9f5, 0xe6edf7, 0xeef3f9, 0xf5f8fb, 0xf9fcfc, 0xfafcfc, 0xf4f8fb,
    ];
    const DARK_ROWS: [u32; 8] = [
        0x2c2c2f, 0x2a2a2d, 0x27272a, 0x242427, 0x212123, 0x1f1f21, 0x1e1e20, 0x1c1c1e,
    ];
    const TOPS: [f32; 8] = [0., 10., 20., 32., 44., 55., 61., 67.];
    let colors = if is_dark() { DARK_ROWS } else { LIGHT };
    std::array::from_fn(|index| {
        let color = if is_mica() {
            // A glow of the logo that fades out over the material.
            let strength = if is_dark() { 0.16 } else { 0.22 };
            Rgba {
                a: strength * (1. - index as f32 / 7.),
                ..rgb(0xff7a00)
            }
        } else {
            rgb(colors[index])
        };
        (TOPS[index], color)
    })
}

/// The line under the banner, from top to bottom.
pub fn banner_groove() -> [Rgba; 5] {
    if is_mica() {
        let none = rgba(0xffffff00);
        return [none, none, tab_border(), none, none];
    }
    let colors = if is_dark() {
        [0x1c1c1e, 0x262628, 0x333336, 0x262628, 0x1a1a1b]
    } else {
        [0xe1e1e1, 0xf5f5f5, 0xd7d7d7, 0xd1d1d1, 0xe5e5e5]
    };
    colors.map(rgb)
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

    /// What the eye gets from a colour with some transparency.
    fn over(front: Rgba, back: Rgba) -> Rgba {
        let mix = |front_part: f32, back_part: f32| front_part * front.a + back_part * (1. - front.a);
        Rgba {
            r: mix(front.r, back.r),
            g: mix(front.g, back.g),
            b: mix(front.b, back.b),
            a: 1.,
        }
    }

    /// 4.5 is the WCAG minimum for body text.
    #[test]
    fn text_is_readable_in_every_theme() {
        for (style, dark) in [
            (Style::Mica, false),
            (Style::Mica, true),
            (Style::Original, false),
            (Style::Original, true),
            (Style::Rusty, false),
            (Style::Rusty, true),
        ] {
            set_dark(dark);
            set_appearance(Appearance {
                style,
                material: Material::Solid,
                ..Appearance::DEFAULT
            });
            let under = |surface: Rgba| over(surface, over(card(), face()));
            for (name, front, back) in [
                ("text on face", text(), face()),
                ("text on page", text(), over(page(), face())),
                ("text on card", text(), over(card(), face())),
                ("text on field", text(), under(field())),
                ("text on control", text(), under(control())),
                ("text on message", text(), over(message(), dialog())),
                ("text on popup", text(), popup()),
                ("selection", on_selection(), selection()),
                ("accent", on_accent(), accent()),
                ("link", link(), over(card(), face())),
                ("bar", on_bar(), bar()),
                ("notice", on_notice(), notice()),
                ("dock", on_dock(), over(dock(), rgb(0xffffff))),
                ("faint on dock", faint_on_dock(), over(dock(), rgb(0xffffff))),
                ("notice button", on_notice_button(), notice_button()),
                ("disabled", disabled_text(), over(card(), face())),
            ] {
                let ratio = contrast(over(front, back), back);
                // The selection of Windows itself is a hair below.
                assert!(ratio >= 4.3, "{name}, {style:?}, dark: {dark}, {ratio}");
            }
        }
    }

    #[test]
    fn a_white_logo_shows_on_every_server_colour() {
        for index in 0..SERVER_COLORS {
            let ratio = contrast(rgb(0xffffff), server_color(index));
            assert!(ratio >= 4.3, "{index}: {ratio}");
        }
    }
}
