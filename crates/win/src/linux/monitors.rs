use x11rb::protocol::randr::ConnectionExt as _;

use super::x11::{display, on};
pub use crate::monitor::Monitor;

/// Primary first, then left to right, top to bottom.
pub fn all() -> Vec<Monitor> {
    let Some(display) = display() else { return Vec::new() };
    let reply = display.connection.randr_get_monitors(display.root, true).ok();
    let Some(reply) = reply.and_then(|cookie| cookie.reply().ok()) else {
        return Vec::new();
    };
    let scale = (display.scale * 100.).round() as u32;
    let mut monitors: Vec<_> = reply
        .monitors
        .into_iter()
        .map(|monitor| Monitor {
            left: monitor.x.into(),
            top: monitor.y.into(),
            width: monitor.width.into(),
            height: monitor.height.into(),
            primary: monitor.primary,
            scale,
        })
        .collect();
    crate::monitor::sort(&mut monitors);
    // Some servers have none.
    if let Some(first) = monitors.first_mut() {
        first.primary = true;
    }
    monitors
}

/// The one with the middle of the window, else the first.
pub fn of_window(hwnd: isize) -> Option<Monitor> {
    let (display, window) = on(hwnd)?;
    let (left, top, width, height) = display.bounds(window)?;
    at((left + width as i32 / 2, top + height as i32 / 2))
}

pub(crate) fn at(point: (i32, i32)) -> Option<Monitor> {
    let monitors = all();
    let found = monitors.iter().find(|monitor| monitor.contains(point));
    found.or(monitors.first()).copied()
}
