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
    div().w_full().flex().flex_col().gap(theme::dp(gap))
}

/// The part of a message above its buttons, on white as in a Windows message box.
pub fn message_body(gap: f32) -> Div {
    column(gap).p(theme::dp(MARGIN + 4.)).bg(theme::message())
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
        .gap(theme::dp(8.))
        .p(theme::dp(MARGIN))
}

/// The room a button takes.
pub fn slot(button: AnyElement) -> Div {
    div().flex_none().h(theme::dp(23.)).min_w(theme::dp(80.)).child(button)
}

/// A group box as high as its content.
pub fn group(title: &str, content: impl IntoElement) -> Div {
    div().w_full().child(widgets::group_box(
        title,
        div()
            .w_full()
            .pt(theme::dp(22.))
            .px(theme::dp(MARGIN))
            .pb(theme::dp(MARGIN))
            .child(content),
    ))
}

/// Larger than the widgets' text, for the main sentence of a message.
pub fn heading(text: impl Into<SharedString>, size: f32) -> Div {
    div()
        .w_full()
        .font_family(theme::heading_font())
        .text_size(theme::dp(size))
        .line_height(theme::dp((size * 1.35).round()))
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
        .gap(theme::dp(MARGIN))
        .child(div().flex_none().child(icon(kind, size, window)))
        .child(div().flex_1().min_w_0().child(content))
}

/// Text of any length and form, an error of a library for instance: it also breaks inside words, and scrolls.
pub fn technical(id: &'static str, text: impl Into<SharedString>) -> Stateful<Div> {
    div()
        .id(id)
        .w_full()
        .max_h(theme::dp(110.))
        .overflow_y_scroll()
        .font_family(theme::font())
        .text_size(theme::text_size())
        .line_height(theme::line_height())
        .text_color(theme::text())
        .child(text.into())
}
