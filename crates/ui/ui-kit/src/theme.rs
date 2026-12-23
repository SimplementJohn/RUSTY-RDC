//! Colours and metrics. The light palette is measured on the reference screenshots at 100 %.
//!
//! The app also follows Windows' dark theme, live: these functions will answer for the current theme, so call them
//! while rendering and never keep a colour or write one (`rgb(...)`) in a view. Add a role here instead.

use gpui_kit::{Rgba, rgb};

/// What "MS Shell Dlg", the font of the mstsc dialogs, stands for.
pub const FONT: &str = "Microsoft Sans Serif";
/// Body text, in pixels: 8 points.
pub const TEXT: f32 = 11.0;
/// Distance between two lines of body text.
pub const LINE_HEIGHT: f32 = 13.0;

pub fn face() -> Rgba {
    rgb(0xf0f0f0)
}
pub fn page() -> Rgba {
    rgb(0xf9f9f9)
}
pub fn field() -> Rgba {
    rgb(0xffffff)
}
/// Buttons and closed lists.
pub fn control() -> Rgba {
    rgb(0xfdfdfd)
}
pub fn text() -> Rgba {
    rgb(0x000000)
}
pub fn disabled_text() -> Rgba {
    rgb(0x6d6d6d)
}
/// Group boxes.
pub fn border() -> Rgba {
    rgb(0xdcdcdc)
}
/// Buttons and closed lists.
pub fn control_border() -> Rgba {
    rgb(0xd0d0d0)
}
/// Default button and focused fields.
pub fn focus_border() -> Rgba {
    rgb(0x0078d4)
}
/// Ticked boxes.
pub fn accent() -> Rgba {
    rgb(0x005fb8)
}
/// Selected text and list rows.
pub fn selection() -> Rgba {
    rgb(0x0078d7)
}
pub fn link() -> Rgba {
    rgb(0x0066cc)
}
pub fn banner_title() -> Rgba {
    rgb(0x003399)
}
