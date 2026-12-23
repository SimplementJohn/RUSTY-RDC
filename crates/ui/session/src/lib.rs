//! The remote desktop window: picture, keyboard, mouse, connection bar, full screen, one window per monitor.

use std::rc::Rc;

use engine::{Event, Failure, Session};
use gpui_kit::*;
use rdpfile::Settings;
use win::monitors::Monitor;

pub struct Options {
    pub title: SharedString,
    pub settings: Settings,
    /// Full screen monitors: one, or all of them with `use multimon`. Empty for a window.
    pub monitors: Vec<Monitor>,
}

/// Opens once `Event::Connected` arrived. `ended` runs once, after every window of the session closed.
/// The caller keeps the event stream and forwards the events that follow to [`SessionHandle::handle`].
pub fn open(
    _session: Rc<Session>,
    _options: Options,
    _ended: Box<dyn FnOnce(Option<Failure>, &mut App)>,
    _cx: &mut App,
) -> SessionHandle {
    todo!()
}

#[derive(Clone)]
pub struct SessionHandle {
    _private: (),
}

impl SessionHandle {
    /// Every event but `Certificate` and `Connected`.
    pub fn handle(&self, _event: Event, _cx: &mut App) {
        todo!()
    }

    /// The main window, as owner of dialogs.
    pub fn hwnd(&self) -> isize {
        todo!()
    }
}
