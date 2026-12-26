//! The remote desktop window: picture, keyboard, mouse, connection bar, full screen, one window per monitor.

mod actions;
mod bar;
mod input;
#[cfg_attr(target_os = "linux", path = "native_linux.rs")]
mod native;
mod picture;
mod pins;
mod placement;
mod remote;
mod shortcuts;
mod stats;
mod switch;
mod view;

use std::{cell::Cell, rc::Rc};

use engine::{Event, Failure, Session};
use gpui_kit::*;
use rdpfile::Settings;
use ui_kit::tile::Face;
use win::monitors::Monitor;

use remote::Remote;

pub struct Options {
    pub title: SharedString,
    pub settings: Settings,
    /// Full screen monitors: one, or all of them with `use multimon`. Empty for a window.
    pub monitors: Vec<Monitor>,
    /// Every monitor of this computer, when asked.
    pub all_monitors: fn() -> Vec<Monitor>,
    /// Whether the user wants UDP. Shown in the stats, where it can be changed for the next connection.
    pub udp: bool,
    pub set_udp: SetUdp,
    /// The charts that stay on the screen.
    pub pins: Pins,
    pub set_pins: SetPins,
    /// The logo of the saved server.
    pub face: Option<Face>,
    /// To the next session, or the one before.
    pub switch: Switch,
    /// Shows the window, given as its number, in the place of another one.
    pub show: Option<Show>,
    /// It went to full screen or back, or to other monitors.
    pub arranged: Rc<dyn Fn(&mut App)>,
}

pub use pins::Pins;
pub use placement::desktop_over;

/// From a task: GPUI is not updating.
pub type Show = Rc<dyn Fn(isize)>;

/// `true`: to the next one.
pub type Switch = Rc<dyn Fn(usize, &mut App)>;

/// Saves the choice of the user.
pub type SetUdp = Rc<dyn Fn(bool, &mut App)>;

/// Saves the choice of the user.
pub type SetPins = Rc<dyn Fn(Pins, &mut App)>;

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

/// The "Stats for nerds" panel with made-up numbers, over no session at all.
pub fn open_stats_demo(title: SharedString, cx: &mut App) {
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::centered(None, size(px(1000.), px(690.)), cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(title),
            ..Default::default()
        }),
        ..Default::default()
    };
    let opened = cx.open_window(options, |window, cx| {
        ui_kit::theme::follow_windows(window, cx);
        cx.new(|_| stats::Demo::new())
    });
    cx.spawn(async move |_| {
        if let Err(error) = opened.await {
            log::error!("the demonstration does not open: {error:#}");
        }
    })
    .detach();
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
