//! Colours and metrics measured on the reference screenshots at 100 %. mstsc has a light theme only.

use gpui_kit::{Rgba, rgb};

pub const FONT: &str = "Segoe UI";
/// Body text, in pixels.
pub const TEXT: f32 = 11.0;

pub fn face() -> Rgba {
    rgb(0xf0f0f0)
}
pub fn page() -> Rgba {
    rgb(0xf9f9f9)
}
pub fn field() -> Rgba {
    rgb(0xffffff)
}
pub fn text() -> Rgba {
    rgb(0x000000)
}
pub fn disabled_text() -> Rgba {
    rgb(0x6d6d6d)
}
pub fn border() -> Rgba {
    rgb(0xdcdcdc)
}
pub fn accent() -> Rgba {
    rgb(0x0067c0)
}
pub fn link() -> Rgba {
    rgb(0x0066cc)
}
pub fn banner_title() -> Rgba {
    rgb(0x003399)
}
