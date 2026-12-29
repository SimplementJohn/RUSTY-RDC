//! Colours and metrics. The light palette of the original style is measured on the reference screenshots at 100 %; the
//! dark one keeps the same roles on dark greys, with the blue of Windows.
//!
//! These functions answer for the current theme, which follows Windows: call them while rendering, never keep a colour
//! and never write one (`rgb(...)`) in a view. Add a role here instead.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use gpui_kit::{
    App, Background, Pixels, Rgba, Window, WindowAppearance, WindowBackgroundAppearance, linear_color_stop,
    linear_gradient, px, rgb, rgba,
};
use win::{
    glass::{Glass, State},
    window::Backdrop,
};

use crate::{fonts, host};

/// Body text: in the original layout, what "MS Shell Dlg", the font of the mstsc dialogs, stands for.
pub fn font() -> &'static str {
    if is_rusty() { rusty_font() } else { CLASSIC_FONT }
}

/// Larger texts.
pub fn heading_font() -> &'static str {
    if is_rusty() { rusty_font() } else { fonts::TEXT }
}

fn rusty_font() -> &'static str {
    host::font().unwrap_or(RUSTY_FONT)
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
    if is_rusty() { px(13. * host_scale()) } else { px(11.) }
}

/// Distance between two lines of body text.
pub fn line_height() -> Pixels {
    dp(13.)
}

/// The Rusty style has the layout of mstsc, larger.
pub fn scale() -> f32 {
    if is_rusty() { 1.25 * host_scale() } else { 1. }
}

/// The text size of Rusty Files. Everything grows with it: the texts must fit.
fn host_scale() -> f32 {
    host::with(|look| f32::from(look.text_percent) / 100.).unwrap_or(1.)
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
    if is_rusty() { dp(6.) } else { px(0.) }
}

/// The scroll bars of Windows have an arrow at each end.
pub fn has_scroll_arrows() -> bool {
    !is_rusty()
}

/// Progress bars are square in Windows.
pub fn progress_radius() -> Pixels {
    if is_rusty() { dp(2.) } else { px(0.) }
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
    /// With [`Material::Glass`].
    pub glass: Glass,
    /// With [`Material::Glass`], in percent: how much of it the surfaces hide.
    pub surface: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// As mstsc, with our icons.
    Rewind,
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
    /// HyperGlass, the glass of Rusty Files.
    Glass,
}

impl Appearance {
    pub const DEFAULT: Self = Self {
        style: Style::Rewind,
        material: Material::Mica,
        opacity: 50,
        glass: Glass {
            frost: 50,
            tint: 50,
            refraction: 50,
            saturation: 50,
        },
        surface: 50,
    };

    /// Those of the sliders, in the order of the GitHub tab.
    pub fn glass_values(&self) -> [u8; 5] {
        let Glass {
            frost,
            tint,
            refraction,
            saturation,
        } = self.glass;
        [frost, tint, refraction, saturation, self.surface]
    }

    pub fn set_glass_values(&mut self, [frost, tint, refraction, saturation, surface]: [u8; 5]) {
        self.glass = Glass {
            frost,
            tint,
            refraction,
            saturation,
        };
        self.surface = surface;
    }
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

/// With the look of Rusty Files, that one.
pub fn appearance() -> Appearance {
    match host::material() {
        Some(material) => Appearance {
            style: Style::Rusty,
            material,
            ..APPEARANCE.get()
        },
        None => APPEARANCE.get(),
    }
}

/// Open windows then need [`dress`].
pub fn set_appearance(appearance: Appearance) {
    APPEARANCE.set(appearance);
}

pub fn is_rusty() -> bool {
    appearance().style == Style::Rusty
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

/// [`dress`] now, and again each time Windows goes from light to dark or back: a material has the shade it was made with.
/// After [`follow_windows`].
pub fn keep_dressed(window: &mut Window, cx: &mut App) {
    dress(window, cx);
    window
        .observe_window_appearance(|window, cx| later(window, cx, dress))
        .detach();
}

/// Once GPUI is done with a change of Windows: it sets the shade of the title bar and the material last, to that of
/// Windows, which may not be ours.
fn later(window: &Window, cx: &App, then: fn(&mut Window, &mut App)) {
    window.spawn(cx, async move |cx| _ = cx.update(then)).detach();
}

/// How long the first picture of the glass is looked for often. It takes about 50 ms.
const FIRST_PICTURE: Duration = Duration::from_millis(300);

/// Takes the acrylic away from under the glass once the glass has a picture.
fn wait_for_glass(window: &Window, cx: &App) {
    let hwnd = win::window::hwnd(window);
    let started = Instant::now();
    window
        .spawn(cx, async move |cx| {
            loop {
                let pause = if started.elapsed() < FIRST_PICTURE { 8 } else { 50 };
                cx.background_executor().timer(Duration::from_millis(pause)).await;
                let state = win::glass::state(hwnd);
                if state == State::Starting {
                    // The window may close before it has any glass.
                    if cx.update(|_, _| ()).is_err() {
                        break;
                    }
                    continue;
                }
                // Else it failed, or the window has something else now: what is behind it stays.
                if state == State::Running {
                    _ = cx.update(|window, _| show_glass(window));
                }
                break;
            }
        })
        .detach();
}

/// Nothing of Windows between the glass and the picture of the window.
fn show_glass(window: &mut Window) {
    HAS_BACKDROP.set(true);
    window.set_background_appearance(WindowBackgroundAppearance::MicaBackdrop);
    win::window::set_backdrop(win::window::hwnd(window), None, is_dark());
    window.refresh();
}

/// Gives the window the chosen material. The ground of the view lets it through.
pub fn dress(window: &mut Window, cx: &mut App) {
    let hwnd = win::window::hwnd(window);
    let look = appearance();
    if look.style == Style::Rusty && look.material == Material::Glass && host::glass_works() {
        let glass = host::with(|look| look.glass).unwrap_or(look.glass);
        if HAS_BACKDROP.get() && win::glass::is_attached(hwnd, is_dark()) {
            // Only its values changed: dressing the window anew would blink under a slider.
            win::glass::set_look(glass);
            return window.refresh();
        }
        if win::glass::attach(hwnd, is_dark(), glass) {
            if win::glass::state(hwnd) == State::Running {
                return show_glass(window);
            }
            // Until the glass has a picture, the window would show the desktop as it is.
            put_behind(window, Some(Backdrop::Acrylic));
            return wait_for_glass(window, cx);
        }
        host::give_up_glass();
    }
    win::glass::detach(hwnd);
    let backdrop = match (appearance().style, appearance().material) {
        (Style::Rewind | Style::Original, _) | (Style::Rusty, Material::Solid) => None,
        (_, Material::Mica) => Some(Backdrop::Mica),
        (_, Material::MicaAlt) => Some(Backdrop::MicaAlt),
        // Glass that does not work here.
        (_, Material::Acrylic | Material::Glass) => Some(Backdrop::Acrylic),
    };
    put_behind(window, backdrop);
}

/// A material of Windows, or a solid window.
fn put_behind(window: &mut Window, backdrop: Option<Backdrop>) {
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

/// Under everything where no material shows through.
pub(crate) fn solid_ground() -> Rgba {
    rgb(if is_dark() { 0x202020 } else { 0xf3f3f3 })
}

/// As the windows of Rusty Files: the colour of the content over that of the window.
fn host_ground() -> Option<Rgba> {
    host::with(|look| {
        let (window, content) = (look.colors.window, look.colors.content);
        if !HAS_BACKDROP.get() {
            return host::over(host::over(content, window), solid_ground());
        }
        if appearance().material == Material::Glass {
            return over_glass(window, content, look.surface);
        }
        host::over(content, window)
    })
}

/// What Rusty Files lays over its glass, `surface` in percent: its two colours, each with the strength it has there.
fn over_glass(window: Rgba, content: Rgba, surface: u8) -> Rgba {
    let (usual, most) = if is_dark() {
        ((0.18, 0.22), (0.40, 0.45))
    } else {
        ((0.20, 0.35), (0.30, 0.50))
    };
    let share = f32::from(surface.min(100)) / 50.;
    let strength = |usual: f32, most: f32| {
        if share <= 1. {
            usual * share
        } else {
            usual + (most - usual) * (share - 1.)
        }
    };
    let with = |color: Rgba, a: f32| Rgba { a, ..color };
    host::over(
        with(content, strength(usual.1, most.1)),
        with(window, strength(usual.0, most.0)),
    )
}

/// The bottom layer of a Rusty window: nearly hides the material at 100 %, and always enough of it to read the text.
fn ground() -> Rgba {
    if let Some(ground) = host_ground() {
        return ground;
    }
    let Appearance {
        material,
        opacity,
        surface,
        ..
    } = appearance();
    if material == Material::Glass && HAS_BACKDROP.get() && host::glass_works() {
        let content = rgb(if is_dark() { 0x141414 } else { 0xffffff });
        return over_glass(solid_ground(), content, surface);
    }
    let alpha = match material {
        _ if !HAS_BACKDROP.get() => 1.,
        Material::Solid => 1.,
        // The desktop shows through this one: text needs more behind it.
        Material::Acrylic | Material::Glass => 0.45 + 0.5 * f32::from(opacity) / 100.,
        Material::Mica | Material::MicaAlt => 0.95 * f32::from(opacity) / 100.,
    };
    Rgba {
        a: alpha,
        ..solid_ground()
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
pub fn follow_windows(window: &mut Window, cx: &mut App) {
    fn take(window: &Window) {
        let windows = matches!(
            window.appearance(),
            WindowAppearance::Dark | WindowAppearance::VibrantDark
        );
        let host = host::with(|look| look.dark);
        set_dark(FORCED.get().or(host).unwrap_or(windows));
        if host::is_present() {
            win::window::set_dark_title(win::window::hwnd(window), host.unwrap_or(windows));
        }
        if let Some(accent) = win::locale::accent_shades() {
            ACCENT.set(accent);
        }
    }
    take(window);
    window
        .observe_window_appearance(|window, cx| {
            take(window);
            window.refresh();
            later(window, cx, |window, _| take(window));
        })
        .detach();
    host::observe(window, cx, |window, _| {
        take(window);
        window.refresh();
    });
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

/// `name: light, dark; Rusty light, Rusty dark;`
macro_rules! roles {
    ($(
        $(#[$doc:meta])*
        $name:ident: $light:literal, $dark:literal; $rusty_light:expr, $rusty_dark:expr;
    )*) => {
        $($(#[$doc])* pub fn $name() -> Rgba {
            if let Some(color) = host::color(stringify!($name)) {
                return color;
            }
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
    face: 0xf0f0f0, 0x161617; ground(), ground();
    /// Tab pages and dialogs.
    page: 0xf9f9f9, 0x1c1c1e; rgba(0xffffff00), rgba(0xffffff00);
    /// Tabs that are not selected, and the faint shadow of the page.
    tab: 0xf3f3f3, 0x161617; rgba(0xffffff00), rgba(0xffffff00);
    tab_border: 0xe5e5e5, 0x333336; rgba(0xffffff00), rgba(0xffffff00);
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
    default_edge: 0x006bbe, 0x2f7fb8; rgba(0xffffff00), rgba(0xffffff00);
    disabled_control: 0xf5f5f5, 0x232325; rgba(0xffffff50), rgba(0xffffff0a);
    disabled_border: 0xe5e5e5, 0x2c2c2f; rgba(0x00000010), rgba(0xffffff10);
    button_hover: 0xe0eef9, 0x38383c; rgba(0xffffffff), rgba(0xffffff22);
    button_pressed: 0xcce4f7, 0x232325; rgba(0x00000010), rgba(0xffffff0c);
    button_pressed_border: 0x005499, 0x2f7fb8; rgba(0x0000001c), rgba(0xffffff1a);
    /// Closed lists.
    list_border: 0xd2d2d2, 0x4a4a4e; rgba(0x0000001c), rgba(0xffffff1a);
    list_hover: 0xf6f6f6, 0x38383c; rgba(0xffffffff), rgba(0xffffff22);
    list_edge: 0xbcbcbc, 0x3f3f42; rgba(0x00000018), rgba(0xffffff00);
    /// Open lists.
    popup: 0xffffff, 0x2c2c2f; rgba(0xf9f9f9ff), rgba(0x2c2c2cff);
    popup_border: 0x8a8a8a, 0x4a4a4e; rgba(0x00000024), rgba(0xffffff24);
    row_hover: 0xe0eef9, 0x38383c; rgba(0x0000000c), rgba(0xffffff14);
    /// The arrow of lists.
    arrow: 0x707070, 0xa1a1a6; rgba(0x5d5d5dff), rgba(0xc8c8c8ff);
    disabled_arrow: 0xb0b0b0, 0x5a5a5f; rgba(0xa0a0a0ff), rgba(0x707070ff);
    text: 0x000000, 0xf4f4f5; rgba(0x000000e6), rgba(0xfffffff2);
    disabled_text: 0x6d6d6d, 0x8e8e93; rgba(0x000000a0), rgba(0xffffffa0);
    /// Group boxes.
    border: 0xdcdcdc, 0x3f3f42; rgba(0x00000014), rgba(0xffffff16);
    /// Default button and focused fields.
    focus_border: 0x0078d4, 0x4cc2ff; windows_accent(), windows_accent();
    /// Ticked boxes, slider thumbs, progress.
    accent: 0x005fb8, 0x4cc2ff; windows_accent(), windows_accent();
    on_accent: 0xffffff, 0x0f0f10; rgba(0xffffffff), rgba(0x000000e6);
    /// Boxes and radio buttons that are not ticked.
    mark: 0xf3f3f3, 0x0f0f10; rgba(0x00000008), rgba(0xffffff0a);
    mark_border: 0x626262, 0x8e8e93; rgba(0x00000080), rgba(0xffffff8c);
    disabled_mark: 0xf9f9f9, 0x1c1c1e; rgba(0x00000005), rgba(0xffffff05);
    /// Also fills a ticked one.
    disabled_mark_border: 0xc5c5c5, 0x4a4a4e; rgba(0x00000038), rgba(0xffffff38);
    /// Lists that scroll, and their bar.
    list: 0xffffff, 0x161617; rgba(0xffffff60), rgba(0x00000024);
    scroll_track: 0xf0f0f0, 0x232325; rgba(0xffffff00), rgba(0xffffff00);
    scroll_thumb: 0xcdcdcd, 0x5a5a5f; rgba(0x00000060), rgba(0xffffff60);
    scroll_thumb_lit: 0xa6a6a6, 0x8e8e93; rgba(0x00000090), rgba(0xffffff98);
    /// Sliders.
    track: 0xe7eaea, 0x2c2c2f; rgba(0x00000050), rgba(0xffffff50);
    track_border: 0xd6d6d6, 0x3f3f42; rgba(0xffffff00), rgba(0xffffff00);
    tick: 0xc4c4c4, 0x5a5a5f; rgba(0x00000038), rgba(0xffffff38);
    disabled_thumb: 0xcccccc, 0x4a4a4e; rgba(0xb0b0b0ff), rgba(0x606060ff);
    /// Selected text and list rows.
    selection: 0x0078d7, 0x1f5f99; windows_accent(), windows_accent();
    on_selection: 0xffffff, 0xf4f4f5; rgba(0xffffffff), rgba(0x000000e6);
    link: 0x0066cc, 0x4cc2ff; windows_accent(), windows_accent();
    banner_title: 0x003399, 0xf4f4f5; rgba(0x000000e6), rgba(0xfffffff2);
    /// The round button of "Show Options".
    round_arrow: 0x2f4a9c, 0x4cc2ff; windows_accent(), windows_accent();
    round_border: 0xa3b0db, 0x4a4a4e; rgba(0x0000001c), rgba(0xffffff1a);
    round_face: 0xe4e9e6, 0x2c2c2f; rgba(0xffffffc0), rgba(0xffffff14);
    round_top: 0xfdfefe, 0x3f3f42; rgba(0xffffff00), rgba(0xffffff00);
    round_above_middle: 0xdce2df, 0x333336; rgba(0xffffff00), rgba(0xffffff00);
    round_below_middle: 0xd3dad6, 0x2c2c2f; rgba(0xffffff00), rgba(0xffffff00);
    round_bottom: 0xe9efeb, 0x333336; rgba(0xffffff00), rgba(0xffffff00);
    close_hover: 0xc42b1c, 0xc42b1c; rgba(0xc42b1cff), rgba(0xc42b1cff);
    /// Tooltips.
    hint: 0xf9f9f9, 0x2c2c2f; rgba(0xf9f9f9ff), rgba(0x2c2c2cff);
    hint_border: 0xe5e5e5, 0x3f3f42; rgba(0x00000024), rgba(0xffffff24);
    hint_text: 0x1b1b1b, 0xf4f4f5; rgba(0x000000e6), rgba(0xfffffff2);
    /// Around a remote desktop smaller than its window.
    surround: 0x202020, 0x202020; rgba(0x202020ff), rgba(0x202020ff);
    /// Behind a dialog.
    dialog: 0xf9f9f9, 0x1c1c1e; ground(), ground();
    /// The upper part of a dialog, with its message.
    message: 0xffffff, 0x0f0f10; rgba(0xffffff80), rgba(0xffffff0a);
    /// Under the content of a group box. The classic one is only a line.
    card: 0xf9f9f9, 0x1c1c1e; rgba(0xffffff99), rgba(0xffffff0d);
    /// The strip at the top of the main window, and its main button.
    notice: 0x0063b1, 0x1f5f99; rgba(0x202020ff), rgba(0x383838ff);
    on_notice: 0xffffff, 0xffffff; rgba(0xffffffff), rgba(0xffffffff);
    notice_button: 0xffffff, 0xffffff; rgba(0xffffffff), rgba(0xffffffff);
    on_notice_button: 0x003e6f, 0x003e6f; rgba(0x202020ff), rgba(0x202020ff);
}

/// The connection bar of a session is the same grey in every style and theme: it lies over the remote picture, which
/// shows through a little.
fn bar_shades() -> [Rgba; 2] {
    [rgba(0x3b3b3ff0), rgba(0x29292cf0)]
}

pub fn bar_ground() -> Background {
    let [top, bottom] = bar_shades();
    linear_gradient(180., linear_color_stop(top, 0.), linear_color_stop(bottom, 1.))
}

/// The bevel: a dark line outside, a light one inside. Both fade out where the bar leaves the edge of the screen.
pub fn bar_edges() -> [Background; 2] {
    [(0x00000020, 0x00000080), (0xffffff08, 0xffffff48)].map(|(top, bottom)| {
        linear_gradient(
            180.,
            linear_color_stop(rgba(top), 0.),
            linear_color_stop(rgba(bottom), 1.),
        )
    })
}

pub fn bar_hover() -> Rgba {
    rgba(0xffffff24)
}

pub fn on_bar() -> Rgba {
    rgb(0xf4f4f5)
}

/// The dock beside the sessions, over any picture: dark, with the orange of the logo, in every style and theme.
pub fn dock() -> Rgba {
    rgba(0x1f1612f2)
}

pub fn dock_border() -> Rgba {
    rgba(0xff9a5050)
}

pub fn dock_hover() -> Rgba {
    rgba(0xffffff24)
}

pub fn on_dock() -> Rgba {
    rgb(0xffffff)
}

pub fn faint_on_dock() -> Rgba {
    rgba(0xffffffb8)
}

/// The session in front in the split screen: its title and its frame, one lighter card. Opaque, they overlap.
pub fn dock_front() -> Rgba {
    rgb(0x453c37)
}

/// The session in front, and the wave at the edge.
pub fn dock_accent() -> Rgba {
    rgb(0xf0722a)
}

/// Where a session that is dragged would land, over any picture.
pub fn drop_zone() -> Rgba {
    Rgba {
        a: 0.35,
        ..dock_accent()
    }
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

/// A terminal is opaque in every style: programs choose their colours for a plain ground.
pub fn terminal_ground() -> Rgba {
    rgb(if is_dark() { 0x17171a } else { 0xfcfcfd })
}

pub fn terminal_text() -> Rgba {
    rgb(if is_dark() { 0xe6e6e9 } else { 0x1f1f23 })
}

/// Behind the selected text, which keeps its colours.
pub fn terminal_selection() -> Rgba {
    if is_dark() { rgba(0x4a7fd08c) } else { rgba(0x8fbdf5a6) }
}

pub fn terminal_cursor() -> Rgba {
    dock_accent()
}

/// The character under it.
pub fn on_terminal_cursor() -> Rgba {
    rgb(0x17171a)
}

/// The 16 colours programs know by their number: black, red, green, yellow, blue, magenta, cyan, white, then brighter
/// ones. Each can be read on the ground, or nearly is it.
pub fn terminal_color(index: u8) -> Rgba {
    const DARK_ONES: [u32; 16] = [
        0x4b4b52, 0xf4716b, 0x5cc46c, 0xd9a63a, 0x6ba8ff, 0xc890f0, 0x4fc1cc, 0xc9c9ce, 0x85858d, 0xff938c, 0x7ee08b,
        0xf0c35a, 0x93c2ff, 0xdcb0ff, 0x79dbe4, 0xffffff,
    ];
    const LIGHT_ONES: [u32; 16] = [
        0x24242a, 0xb3261e, 0x1c6e2c, 0x7d5700, 0x1d5fbf, 0x8a3ab9, 0x0f6b75, 0x6b6b73, 0x55555c, 0xc2352c, 0x1f7a36,
        0x8a6100, 0x2a6bd0, 0x9647c4, 0x13747f, 0x8a8a92,
    ];
    let colors = if is_dark() { DARK_ONES } else { LIGHT_ONES };
    rgb(colors[usize::from(index % 16)])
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
    std::array::from_fn(|index| (TOPS[index], rgb(colors[index])))
}

/// The line under the banner, from top to bottom.
pub fn banner_groove() -> [Rgba; 5] {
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
            (Style::Rewind, false),
            (Style::Rewind, true),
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
                ("top of the bar", on_bar(), over(bar_shades()[0], rgb(0xffffff))),
                ("bottom of the bar", on_bar(), over(bar_shades()[1], rgb(0xffffff))),
                ("notice", on_notice(), notice()),
                ("dock", on_dock(), over(dock(), rgb(0xffffff))),
                ("faint on dock", faint_on_dock(), over(dock(), rgb(0xffffff))),
                ("terminal", terminal_text(), terminal_ground()),
                (
                    "text under the cursor of a terminal",
                    on_terminal_cursor(),
                    terminal_cursor(),
                ),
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
    fn rewind_is_the_original_look_with_our_icons() {
        assert_eq!(Appearance::DEFAULT.style, Style::Rewind);
        let look = |style| {
            set_appearance(Appearance {
                style,
                ..Appearance::DEFAULT
            });
            (
                (font(), scale(), page(), accent(), has_scroll_arrows()),
                has_own_icons(),
            )
        };
        let (rewind, original) = (look(Style::Rewind), look(Style::Original));
        assert_eq!(rewind.0, original.0);
        assert!(rewind.1 && !original.1);
    }

    #[test]
    fn the_look_of_rusty_files_is_the_rusty_style_with_its_colours() {
        let color = |value| rgba(value);
        set_dark(true);
        host::set(host::HostLook {
            dark: true,
            font: "Segoe UI Variable Text".into(),
            text_percent: 125,
            material: Material::Solid,
            glass: host::Glass {
                frost: 50,
                tint: 50,
                refraction: 50,
                saturation: 50,
            },
            surface: 50,
            colors: host::Colors {
                window: color(0x20202066),
                content: color(0x14141473),
                card: color(0x2c2c2cff),
                text: color(0xfffffff0),
                text_secondary: color(0xffffffb3),
                border: color(0xffffff14),
                accent: color(0xdb9ee5ff),
                accent_text: color(0x000000e6),
                hover: color(0xffffff0f),
                pressed: color(0xffffff1a),
            },
        });
        assert_eq!(APPEARANCE.get().style, Style::Rewind);
        assert!(is_rusty() && has_own_icons());
        assert_eq!((font(), text_size()), ("Segoe UI Variable Text", px(16.25)));
        assert_eq!(accent(), color(0xdb9ee5ff));
        // Nothing shows through without a material.
        assert!((face().a - 1.).abs() < 0.001 && (popup().a - 1.).abs() < 0.001);
        for (name, front, back) in [
            ("text", text(), face()),
            ("text on card", text(), over(card(), face())),
            ("text on popup", text(), popup()),
            ("disabled", disabled_text(), over(card(), face())),
            ("accent", on_accent(), accent()),
        ] {
            let ratio = contrast(over(front, back), back);
            assert!(ratio >= 4.3, "{name}: {ratio}");
        }

        host::follow(false);
        assert_eq!((appearance(), font()), (Appearance::DEFAULT, CLASSIC_FONT));
    }

    /// The numbers of Rusty Files, in its `glass_washes`.
    #[test]
    fn the_glass_is_covered_as_in_rusty_files() {
        set_dark(true);
        let (window, content) = (rgb(0x202020), rgb(0x141414));
        let covers = |surface| over_glass(window, content, surface).a;
        assert_eq!(covers(0), 0.);
        assert!((covers(50) - (1. - 0.82 * 0.78)).abs() < 0.001);
        assert!((covers(100) - (1. - 0.6 * 0.55)).abs() < 0.001);
        assert_eq!(covers(200), covers(100));
        let mut look = Appearance::DEFAULT;
        look.set_glass_values([1, 2, 3, 4, 5]);
        assert_eq!(
            (look.glass_values(), look.glass.frost, look.surface),
            ([1, 2, 3, 4, 5], 1, 5)
        );
    }

    #[test]
    fn a_white_logo_shows_on_every_server_colour() {
        for index in 0..SERVER_COLORS {
            let ratio = contrast(rgb(0xffffff), server_color(index));
            assert!(ratio >= 4.3, "{index}: {ratio}");
        }
    }
}
