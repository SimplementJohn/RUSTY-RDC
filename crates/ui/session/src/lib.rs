//! The remote desktop window: picture, keyboard, mouse, connection bar, full screen, one window per monitor.

mod bar;
mod input;
mod native;
mod picture;
mod placement;
mod remote;
mod shortcuts;
mod view;

use std::{cell::Cell, rc::Rc};

use engine::{Event, Failure, Session};
use gpui_kit::*;
use rdpfile::Settings;
use win::monitors::Monitor;

use remote::Remote;

pub struct Options {
    pub title: SharedString,
    pub settings: Settings,
    /// Full screen monitors: one, or all of them with `use multimon`. Empty for a window.
    pub monitors: Vec<Monitor>,
}

/// Gets why the session ended, `None` when the user closed it or signed out.
pub type Ended = Box<dyn FnOnce(Option<Failure>, &mut App)>;

/// Opens once `Event::Connected` arrived. `ended` runs once, after every window of the session closed.
/// The caller keeps the event stream and forwards the events that follow to [`SessionHandle::handle`].
pub fn open(session: Rc<Session>, options: Options, ended: Ended, cx: &mut App) -> SessionHandle {
    let hwnd = Rc::new(Cell::new(0));
    let remote = cx.new(|cx| Remote::new(session, options, hwnd.clone(), ended, cx));
    remote.update(cx, |remote, cx| remote.open_windows(cx));
    SessionHandle { remote, hwnd }
}

#[derive(Clone)]
pub struct SessionHandle {
    remote: Entity<Remote>,
    hwnd: Rc<Cell<isize>>,
}

impl SessionHandle {
    /// Every event but `Certificate` and `Connected`.
    pub fn handle(&self, event: Event, cx: &mut App) {
        self.remote.update(cx, |remote, cx| remote.handle(event, cx));
    }

    /// The main window, as owner of dialogs. 0 until GPUI opened it, just after [`open`], and once the session ended.
    pub fn hwnd(&self) -> isize {
        self.hwnd.get()
    }
}

#[cfg(test)]
mod tests;
