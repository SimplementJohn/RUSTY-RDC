//! A window over the others that never takes the keyboard, and only exists where it has something to show.

use x11rb::protocol::{
    shape::{self, ConnectionExt as _},
    xproto::{ClipOrdering, ConfigureWindowAux, ConnectionExt as _, Rectangle, StackMode},
};

use super::x11::{display, on};

/// Left, top, width and height, in physical pixels.
pub type Area = (i32, i32, i32, i32);

/// GPUI makes a pop-up window that the window manager leaves alone: it has no frame and takes no keyboard already.
pub fn prepare(_: isize) {}

/// Whether [`put_on`] works here. Window managers put a frame around the other windows, and order those.
pub const CAN_BE_COVERED: bool = false;

/// Above every other window.
pub fn raise(hwnd: isize) {
    let Some((display, window)) = on(hwnd) else { return };
    let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
    display.send(display.connection.configure_window(window, &above));
}

/// See [`CAN_BE_COVERED`].
pub fn put_on(hwnd: isize, _: isize) {
    raise(hwnd);
}

/// Also above every other window.
pub fn place(hwnd: isize, (left, top, width, height): Area) {
    let Some((display, window)) = on(hwnd) else { return };
    let place = ConfigureWindowAux::new()
        .x(left)
        .y(top)
        .width(width.max(1) as u32)
        .height(height.max(1) as u32)
        .stack_mode(StackMode::ABOVE);
    display.send(display.connection.configure_window(window, &place));
}

pub fn set_visible(hwnd: isize, visible: bool) {
    let Some((display, window)) = on(hwnd) else { return };
    if visible {
        display.send(display.connection.map_window(window));
        let above = ConfigureWindowAux::new().stack_mode(StackMode::ABOVE);
        display.send(display.connection.configure_window(window, &above));
    } else {
        display.send(display.connection.unmap_window(window));
    }
}

/// The window only exists there: elsewhere the mouse reaches what is behind. The places are relative to the window.
pub fn set_shape(hwnd: isize, areas: &[Area]) {
    let Some((display, window)) = on(hwnd) else { return };
    let areas: Vec<_> = areas
        .iter()
        .map(|&(x, y, width, height)| Rectangle {
            x: x as i16,
            y: y as i16,
            width: width.max(0) as u16,
            height: height.max(0) as u16,
        })
        .collect();
    for kind in [shape::SK::BOUNDING, shape::SK::INPUT] {
        display.send(display.connection.shape_rectangles(
            shape::SO::SET,
            kind,
            ClipOrdering::UNSORTED,
            window,
            0,
            0,
            &areas,
        ));
    }
}

/// Where the mouse is on the screens.
pub fn mouse() -> Option<(i32, i32)> {
    let display = display()?;
    let place = display.connection.query_pointer(display.root).ok()?.reply().ok()?;
    Some((place.root_x.into(), place.root_y.into()))
}
