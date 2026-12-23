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
    widgets::{group_box, text},
};
use win::icons::Icon;

use crate::layout::{place, x, y};

fn page() -> Div {
    div().relative()
}

fn group(bounds: (i32, i32, i32, i32), title: &str) -> Div {
    place(bounds, group_box(title, Empty))
}

fn picture(left: i32, top: i32, which: Icon, window: &Window) -> Div {
    div()
        .absolute()
        .left(x(left))
        .top(y(top))
        .child(icon(which, 32., window))
}

fn paragraph(bounds: (i32, i32, i32, i32), content: &'static str) -> Div {
    place(bounds, text(content, theme::text()))
}
