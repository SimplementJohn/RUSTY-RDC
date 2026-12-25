//! The window of a terminal: text, keyboard, mouse, search, full screen. It stays open when the connection is lost.

mod draw;
mod preview;
mod search;
mod view;

use std::{cell::Cell, rc::Rc, sync::Arc};

use gpui_kit::*;
use ssh::{Event, Failure, Terminal};
use win::monitors::Monitor;

use view::View;

/// Of the text, in logical pixels.
pub const DEFAULT_SIZE: f32 = 15.;

/// Runs once, after the window closed.
pub type Ended = Box<dyn FnOnce(&mut App)>;
pub type SetTextSize = Rc<dyn Fn(f32, &mut App)>;
/// `true`: to the next session. `false`: to the one before.
pub type Switch = Rc<dyn Fn(bool, &mut App)>;

pub struct Options {
    /// The name of the server.
    pub title: SharedString,
    /// Instead of [`DEFAULT_SIZE`], and saves the choice of the user.
    pub text_size: f32,
    pub set_text_size: SetTextSize,
    pub switch: Switch,
    /// It went to full screen or back.
    pub arranged: Rc<dyn Fn(&mut App)>,
    /// The user wants the lost connection back. Its progress comes to [`TerminalHandle::set_link`].
    pub reconnect: Rc<dyn Fn(&mut App)>,
}

/// What is at the other end of the window.
#[derive(Clone, Debug)]
pub enum Link {
    Connected,
    Connecting,
    Lost(Failure),
}

/// Opens at once.
pub fn open(terminal: Terminal, options: Options, ended: Ended, cx: &mut App) -> TerminalHandle {
    let hwnd = Rc::new(Cell::new(0));
    let view = cx.new(|cx| View::new(terminal, options, hwnd.clone(), ended, cx));
    let shown = view.clone();
    let opening = view.update(cx, |view, cx| view.window_options(cx));
    let opened = cx.open_window(opening, move |window, cx| {
        shown.update(cx, |view, cx| view.opened(window, cx));
        shown
    });
    let handle = TerminalHandle {
        view: view.clone(),
        hwnd,
    };
    cx.spawn(async move |cx| {
        let window = match opened.await {
            Ok(window) => window,
            Err(error) => {
                log::error!("the terminal does not open: {error:#}");
                return cx.update(|cx| view.update(cx, |view, cx| view.close(cx)));
            }
        };
        let measured = window.update(cx, |view, window, _| {
            let physical = |length: Pixels| (length.as_f32() * window.scale_factor()).round() as u32;
            let size = view.first_size();
            (view.hwnd(), physical(size.width), physical(size.height))
        });
        // An error: it was closed before it could show.
        let Ok((hwnd, width, height)) = measured else { return };
        // Windows calls GPUI back in these: no update may be running. GPUI applies its own size only to windows it
        // shows itself.
        win::window::set_client_size(hwnd, width, height);
        win::window::center(hwnd);
        win::window::set_visible(hwnd, true);
        win::window::set_app_icon(hwnd);
        win::foreground::bring(hwnd);
    })
    .detach();
    handle
}

#[derive(Clone)]
pub struct TerminalHandle {
    view: Entity<View>,
    hwnd: Rc<Cell<isize>>,
}

impl TerminalHandle {
    /// `Changed`, `Title` and `Bell`; the others are for the caller.
    pub fn handle(&self, event: Event, cx: &mut App) {
        self.view.update(cx, |view, cx| view.handle(event, cx));
    }

    pub fn set_link(&self, link: Link, cx: &mut App) {
        self.view.update(cx, |view, cx| view.set_link(link, cx));
    }

    /// As owner of dialogs. 0 until the window is there, and once it closed.
    pub fn hwnd(&self) -> isize {
        self.hwnd.get()
    }

    pub fn windows(&self) -> Vec<isize> {
        Some(self.hwnd()).filter(|hwnd| *hwnd != 0).into_iter().collect()
    }

    pub fn activate(&self, cx: &mut App) {
        let hwnd = self.hwnd();
        // GPUI must not be updating.
        cx.spawn(async move |_| {
            if hwnd != 0 {
                win::foreground::bring(hwnd);
            }
        })
        .detach();
    }

    pub fn minimize(&self, cx: &mut App) {
        self.view.update(cx, |view, cx| view.minimize(cx));
    }

    pub fn close(&self, cx: &mut App) {
        self.view.update(cx, |view, cx| view.close(cx));
    }

    /// Nobody sees it: it draws nothing until this is over.
    pub fn set_covered(&self, covered: bool, cx: &mut App) {
        self.view.update(cx, |view, cx| view.set_covered(covered, cx));
    }

    /// The monitor it fills.
    pub fn only_monitor(&self, cx: &App) -> Option<Monitor> {
        self.view.read(cx).only_monitor()
    }

    /// Whether the keys that go to another session are for us, or for the program that runs there.
    pub fn set_can_switch(&self, can_switch: bool, cx: &mut App) {
        self.view.update(cx, |view, _| view.can_switch = can_switch);
    }

    pub fn set_title(&self, title: SharedString, cx: &mut App) {
        self.view.update(cx, |view, cx| view.set_title(title, cx));
    }

    /// The text as last drawn, at most this large, in physical pixels.
    pub fn preview(&self, most: (u32, u32), cx: &App) -> Option<Arc<RenderImage>> {
        self.view.read(cx).preview(most)
    }
}

#[cfg(test)]
mod tests;
