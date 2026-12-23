//! Layout pieces shared by the dialogs.

use gpui_kit::*;
use ui_kit::{i18n::tr, icon::icon, theme, widgets};
use win::icons::Icon;

pub const MARGIN: f32 = 12.;

/// The title bar of most mstsc dialogs.
pub fn app_title() -> &'static str {
    tr("Connexion Bureau à distance", "Remote Desktop Connection")
}

pub fn column(gap: f32) -> Div {
    div().w_full().flex().flex_col().gap(px(gap))
}

/// The part of a message above its buttons, on white as in a Windows message box.
pub fn message_body(gap: f32) -> Div {
    column(gap).p(px(MARGIN + 4.)).bg(theme::field())
}

/// The buttons, at the bottom right.
pub fn buttons(buttons: impl IntoIterator<Item = AnyElement>) -> Div {
    bar().children(buttons.into_iter().map(slot))
}

/// A bar under a [`message_body`].
pub fn bar() -> Div {
    div()
        .w_full()
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.))
        .p(px(MARGIN))
}

/// The room a button takes.
pub fn slot(button: AnyElement) -> Div {
    div().flex_none().h(px(23.)).min_w(px(80.)).child(button)
}

/// A group box as high as its content.
pub fn group(title: &str, content: impl IntoElement) -> Div {
    div().w_full().child(widgets::group_box(
        title,
        div().w_full().pt(px(22.)).px(px(MARGIN)).pb(px(MARGIN)).child(content),
    ))
}

/// Larger than the widgets' text, for the main sentence of a message.
pub fn heading(text: impl Into<SharedString>, size: f32) -> Div {
    div()
        .w_full()
        .font_family("Segoe UI")
        .text_size(px(size))
        .line_height(px((size * 1.35).round()))
        .text_color(theme::text())
        .child(text.into())
}

pub fn paragraph(text: impl Into<SharedString>) -> Div {
    div().w_full().child(widgets::text(text, theme::text()))
}

/// An icon and what is beside it.
pub fn beside_icon(kind: Icon, size: f32, content: impl IntoElement, window: &Window) -> Div {
    div()
        .w_full()
        .flex()
        .gap(px(MARGIN))
        .child(div().flex_none().child(icon(kind, size, window)))
        .child(div().flex_1().min_w_0().child(content))
}

/// Text of any length and form, an error of a library for instance: it also breaks inside words, and scrolls.
pub fn technical(id: &'static str, text: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .max_h(px(110.))
        .overflow_y_scroll()
        .font_family(theme::FONT)
        .text_size(px(theme::TEXT))
        .line_height(px(theme::LINE_HEIGHT))
        .text_color(theme::text())
        .child(text.into())
}
