//! Which window the user works with.

use std::{rc::Rc, time::Duration};

use x11rb::protocol::{
    screensaver::ConnectionExt as _,
    xproto::{AtomEnum, ConnectionExt as _},
};

use super::{
    events,
    x11::{display, on},
};

/// Calls back until it is dropped.
pub struct Watch(());

/// `changed` runs in the thread of the windows, when another window comes to the front. `moved` runs when one of those
/// given to [`follow`] moves or changes its size. They must not use GPUI. One at a time.
pub fn watch(changed: impl Fn() + 'static, moved: impl Fn(isize) + 'static) -> Option<Watch> {
    events::display()?;
    events::MOVED.set(Some(Rc::new(moved)));
    events::FRONT.set(Some(Rc::new(changed)));
    Some(Watch(()))
}

impl Drop for Watch {
    fn drop(&mut self) {
        _ = events::FRONT.try_with(|front| front.take());
        _ = events::MOVED.try_with(|moved| moved.take());
    }
}

/// Tells the [`Watch`] where this window goes.
pub fn follow(hwnd: isize) {
    if let Some(window) = super::x11::window(hwnd) {
        events::select(window);
    }
}

/// How long ago the user last touched the mouse or the keyboard, in any program.
pub fn idle() -> Duration {
    let Some(display) = display().filter(|display| display.has_extension("MIT-SCREEN-SAVER")) else {
        return Duration::ZERO;
    };
    let reply = display.connection.screensaver_query_info(display.root).ok();
    let reply = reply.and_then(|cookie| cookie.reply().ok());
    reply.map_or(Duration::ZERO, |reply| {
        Duration::from_millis(reply.ms_since_user_input.into())
    })
}

/// The window in front, 0 when there is none.
pub fn window() -> isize {
    let Some(display) = display() else { return 0 };
    let active = display.property(display.root, display.atoms._NET_ACTIVE_WINDOW, AtomEnum::WINDOW);
    active.first().map_or(0, |window| *window as isize)
}

/// The one of these windows that the mouse is on, unless another program covers it there.
pub fn under_mouse(windows: &[isize]) -> Option<isize> {
    /// The window manager puts a few frames around a window.
    const DEPTH: usize = 8;
    let display = display()?;
    let mut under = display.root;
    for _ in 0..DEPTH {
        under = display.connection.query_pointer(under).ok()?.reply().ok()?.child;
        if windows.contains(&(under as isize)) {
            return Some(under as isize);
        }
        if under == x11rb::NONE {
            break;
        }
    }
    None
}

/// The window in front is one of this program.
pub fn is_ours() -> bool {
    let Some((display, window)) = on(window()) else {
        return false;
    };
    let process = display.property(window, display.atoms._NET_WM_PID, AtomEnum::CARDINAL);
    process.first() == Some(&std::process::id())
}

pub fn is_minimized(hwnd: isize) -> bool {
    on(hwnd).is_some_and(|(display, window)| display.has_state(window, display.atoms._NET_WM_STATE_HIDDEN))
}

/// Brings a window to the front, restored if it was minimized.
pub fn bring(hwnd: isize) {
    let Some((display, window)) = on(hwnd) else { return };
    display.send(display.connection.map_window(window));
    // From a normal application, at the time of now.
    display.message(
        window,
        display.atoms._NET_ACTIVE_WINDOW,
        [1, x11rb::CURRENT_TIME, 0, 0, 0],
    );
}
