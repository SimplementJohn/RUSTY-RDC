//! The look of Rusty Files, for its add-on and for who has both programs: it is the Rusty style with the colours, the font, the text size
//! and the material that the user chose there. `app` reads them, `theme` draws with them.

use std::cell::{Cell, RefCell};

use gpui_kit::{App, Global, Rgba, Window};
pub use win::glass::Glass;

use crate::theme::Material;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub window: Rgba,
    pub content: Rgba,
    pub card: Rgba,
    pub text: Rgba,
    pub text_secondary: Rgba,
    pub border: Rgba,
    pub accent: Rgba,
    pub accent_text: Rgba,
    pub hover: Rgba,
    pub pressed: Rgba,
}

#[derive(Clone, Debug, PartialEq)]
pub struct HostLook {
    pub dark: bool,
    /// The one of the Rusty style when empty.
    pub font: String,
    pub text_percent: u16,
    pub material: Material,
    /// With [`Material::Glass`].
    pub glass: Glass,
    /// With [`Material::Glass`], in percent: how much the colours of the window cover it.
    pub surface: u8,
    pub colors: Colors,
}

/// Set when the look of the host changes: the windows draw again.
pub struct LookChanged;

impl Global for LookChanged {}

thread_local! {
    static LOOK: RefCell<Option<HostLook>> = const { RefCell::new(None) };
    static FONT: Cell<&'static str> = const { Cell::new("") };
    /// The user may prefer one of our own styles.
    static FOLLOWED: Cell<bool> = const { Cell::new(true) };
    static GLASS_WORKS: Cell<bool> = const { Cell::new(true) };
}

/// Whether there is a look to follow.
pub fn is_present() -> bool {
    LOOK.with_borrow(Option::is_some)
}

/// Whether it is the look of our windows.
pub fn is_followed() -> bool {
    FOLLOWED.get() && is_present()
}

pub fn follow(on: bool) {
    FOLLOWED.set(on);
}

/// Before the windows open, or with [`changed`] after it.
pub fn set(mut look: HostLook) {
    look.text_percent = look.text_percent.clamp(75, 150);
    if FONT.get() != look.font {
        // It changes a few times at most, when the user tries fonts, and GPUI wants names that stay.
        FONT.set(String::leak(look.font.clone()));
    }
    LOOK.set(Some(look));
}

/// Every window takes the look again.
pub fn changed(cx: &mut App) {
    cx.set_global(LookChanged);
}

/// `then` runs at each change, for as long as the window is open.
pub fn observe(window: &mut Window, cx: &mut App, then: impl Fn(&mut Window, &mut App) + 'static) {
    window
        .observe_global::<LookChanged>(cx, move |window, cx| then(window, cx))
        .detach();
}

/// The windows get acrylic instead, as in Rusty Files.
pub fn give_up_glass() {
    GLASS_WORKS.set(false);
}

/// When the user chooses HyperGlass again: a monitor or a driver may be back.
pub fn try_glass_again() {
    GLASS_WORKS.set(true);
}

pub fn glass_works() -> bool {
    GLASS_WORKS.get()
}

/// `None` when the look is not followed.
pub(crate) fn with<T>(read: impl FnOnce(&HostLook) -> T) -> Option<T> {
    if !FOLLOWED.get() {
        return None;
    }
    LOOK.with_borrow(|look| look.as_ref().map(read))
}

pub(crate) fn material() -> Option<Material> {
    let material = with(|look| look.material)?;
    Some(if material == Material::Glass && !GLASS_WORKS.get() {
        Material::Acrylic
    } else {
        material
    })
}

pub(crate) fn font() -> Option<&'static str> {
    Some(FONT.get()).filter(|font| !font.is_empty() && is_followed())
}

/// One colour over another, both with some transparency.
pub(crate) fn over(front: Rgba, back: Rgba) -> Rgba {
    let a = front.a + back.a * (1. - front.a);
    let mix = |front_part: f32, back_part: f32| {
        if a <= 0. {
            0.
        } else {
            (front_part * front.a + back_part * back.a * (1. - front.a)) / a
        }
    };
    Rgba {
        r: mix(front.r, back.r),
        g: mix(front.g, back.g),
        b: mix(front.b, back.b),
        a,
    }
}

/// What a role of the theme is there. `None`: the Rusty style has its own colour for it.
pub(crate) fn color(role: &str) -> Option<Rgba> {
    with(|look| {
        let colors = &look.colors;
        Some(match role {
            "text" | "hint_text" | "banner_title" => colors.text,
            "disabled_text" => colors.text_secondary,
            "accent" | "focus_border" | "selection" | "link" | "round_arrow" => colors.accent,
            "on_accent" | "on_selection" => colors.accent_text,
            "border" | "control_border" | "list_border" | "field_border" | "popup_border" | "hint_border" => {
                colors.border
            }
            "row_hover" => colors.hover,
            "button_pressed" => colors.pressed,
            // Over other things: nothing may show through.
            "popup" | "hint" => over(colors.card, over(colors.window, crate::theme::solid_ground())),
            _ => return None,
        })
    })?
}
