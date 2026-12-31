//! A window over the others that never takes the keyboard, and only exists where it has something to show.

use std::sync::{Mutex, PoisonError};

use x11rb::protocol::{
    shape::{self, ConnectionExt as _},
    xproto::{ClipOrdering, ConfigureWindowAux, ConnectionExt as _, Rectangle, StackMode, Window},
};

use super::{
    window,
    x11::{display, on},
};

/// Left, top, width and height, in physical pixels.
pub type Area = (i32, i32, i32, i32);

/// At an edge of the inside of another window, from its top.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Inside {
    pub host: isize,
    /// At its right edge, else at its left one.
    pub right: bool,
    pub width: i32,
    pub height: i32,
}

/// The window that goes along with another one. Locked while it moves: two threads do that.
static STAYS: Mutex<Option<(isize, Inside)>> = Mutex::new(None);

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

/// Puts it inside of another window, where it stays until the next [`place`]. See [`go_along`].
pub fn stay_in(hwnd: isize, inside: Inside) {
    let mut stays = STAYS.lock().unwrap_or_else(PoisonError::into_inner);
    *stays = Some((hwnd, inside));
    if let Some((left, top)) = corner_in(inside) {
        put(hwnd, (left, top, inside.width, inside.height));
    }
}

/// `None` while the other window is minimized.
fn corner_in(inside: Inside) -> Option<(i32, i32)> {
    let (left, top, width, _) = window::client_bounds(inside.host)?;
    let across = if inside.right { width as i32 - inside.width } else { 0 };
    Some((left + across, top))
}

/// This window moved. For the thread that hears it from the X server: a task of the windows would come later, and the one
/// inside would be seen to run behind.
pub(crate) fn go_along(host: Window) {
    let stays = STAYS.lock().unwrap_or_else(PoisonError::into_inner);
    let Some((hwnd, inside)) = stays.filter(|(_, inside)| inside.host == host as isize) else {
        return;
    };
    if let Some((left, top)) = corner_in(inside)
        && let Some((display, window)) = on(hwnd)
    {
        let place = ConfigureWindowAux::new().x(left).y(top);
        display.send(display.connection.configure_window(window, &place));
    }
}

/// To a place of its own, also above every other window. It no longer goes along with another one.
pub fn place(hwnd: isize, area: Area) {
    let mut stays = STAYS.lock().unwrap_or_else(PoisonError::into_inner);
    if stays.is_some_and(|(stays, _)| stays == hwnd) {
        *stays = None;
    }
    put(hwnd, area);
}

fn put(hwnd: isize, (left, top, width, height): Area) {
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
