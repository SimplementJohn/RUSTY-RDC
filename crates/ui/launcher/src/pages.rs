//! The option tabs. Rectangles are those of the mstsc dialogs, in dialog units. The GitHub tab is ours.

mod advanced;
mod display;
mod experience;
mod general;
mod github;
mod local_resources;

use gpui_kit::*;
use ui_kit::{
    icon::icon,
    theme,
    widgets::{group_box, text, text_about_files},
};
use win::icons::Icon;

use crate::layout::{place, x, y};

pub(crate) fn page() -> Div {
    div().relative()
}

pub(crate) fn group(bounds: (i32, i32, i32, i32), title: &str) -> Div {
    place(bounds, group_box(title, Empty))
}

pub(crate) fn picture(left: i32, top: i32, which: Icon, window: &Window) -> Div {
    div()
        .absolute()
        .left(x(left))
        .top(y(top))
        .child(icon(which, 32., window))
}

fn paragraph(bounds: (i32, i32, i32, i32), content: &'static str) -> Div {
    place(bounds, text(content, theme::text()))
}

/// The same, with `.rdp` and `.rrdp` in bold.
pub(crate) fn paragraph_about_files(bounds: (i32, i32, i32, i32), content: &'static str) -> Div {
    place(bounds, text_about_files(content, theme::text()))
}
