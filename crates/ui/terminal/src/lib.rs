//! The window of a terminal: text, keyboard, mouse, search, full screen. It stays open when the connection is lost.

mod draw;
mod files;
mod ink;
mod overlay;
mod preview;
mod search;
mod selection;
mod stats;
mod view;

use std::{cell::Cell, path::PathBuf, pin::Pin, rc::Rc, sync::Arc, time::Duration};

use gpui_kit::*;
use ssh::{Event, Failure, FileError, Files, Terminal};
use ui_kit::{part::Part, tile::Face};
use win::monitors::Monitor;

use view::View;

/// Of the text, in logical pixels.
pub const DEFAULT_SIZE: f32 = 15.;

/// Runs once, after the window closed.
pub type Ended = Box<dyn FnOnce(&mut App)>;
pub type SetTextSize = Rc<dyn Fn(f32, &mut App)>;
/// To this tile of the dock, from 0.
pub type Switch = Rc<dyn Fn(usize, &mut App)>;

/// How long between two measures. `None`: no more of them.
pub type SetPace = Rc<dyn Fn(Option<Duration>, &mut App)>;

/// `None` without a connection.
pub type OpenFiles = Rc<dyn Fn(&App) -> Option<Pin<Box<dyn Future<Output = Result<Files, FileError>>>>>>;

/// From a task: GPUI is not updating.
pub type Show = Rc<dyn Fn(isize)>;

pub struct Options {
    /// The name of the server.
    pub title: SharedString,
    /// Of the saved server.
    pub face: Option<Face>,
    /// Instead of [`DEFAULT_SIZE`], and saves the choice of the user.
    pub text_size: f32,
    pub set_text_size: SetTextSize,
    pub switch: Switch,
    /// It went to full screen or back.
    pub arranged: Rc<dyn Fn(&mut App)>,
    /// Shows the window, given as its number, in the place of another one.
    pub show: Option<Show>,
    /// The user wants the lost connection back. Its progress comes to [`TerminalHandle::set_link`].
    pub reconnect: Rc<dyn Fn(&mut App)>,
    /// How often to send `Measured` from now on, also after a new connection.
    pub measure: SetPace,
    /// The way to the files of the server.
    pub files: OpenFiles,
    /// Where they arrive on this computer.
    pub downloads: Rc<dyn Fn() -> Option<PathBuf>>,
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
    let show = options.show.clone();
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
        win::window::set_app_icon(hwnd);
        if let Some(show) = show {
            return show(hwnd);
        }
        win::window::set_visible(hwnd, true);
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
    /// `Changed` and `Measured`; the others are for the caller.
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

    /// `show` brings the window to the front, given as its number.
    pub fn activate(&self, show: impl FnOnce(isize) + 'static, cx: &mut App) {
        let hwnd = self.hwnd();
        // GPUI must not be updating.
        cx.spawn(async move |_| {
            if hwnd != 0 {
                show(hwnd);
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

    /// Takes the full screen of the window it replaces, or its lack of it. The caller moves the window.
    pub fn set_fullscreen(&self, fullscreen: bool, cx: &mut App) {
        self.view.update(cx, |view, cx| view.set_fullscreen(fullscreen, cx));
    }

    /// While it shares the screen with others.
    pub fn set_part(&self, part: Option<Part>, cx: &mut App) {
        self.view.update(cx, |view, _| view.part = part);
    }

    /// How many tiles the dock has: with several, Alt and a digit are for us, not for the program that runs there.
    pub fn set_tiles(&self, tiles: usize, cx: &mut App) {
        self.view.update(cx, |view, _| view.tiles = tiles);
    }

    /// Types a command and Enter, in place of what waits on the line. Not while a program such as an editor, or a
    /// question, would get it: returns whether it was typed.
    #[must_use]
    pub fn run(&self, command: &str, cx: &mut App) -> bool {
        self.view.update(cx, |view, cx| view.run(command, cx))
    }

    /// The files of the server, beside the text.
    pub fn show_files(&self, cx: &mut App) {
        self.view.update(cx, |view, cx| view.open_files(cx));
    }

    /// A new connection in the same window, in place of the one that is there or was lost.
    pub fn reconnect(&self, cx: &mut App) {
        self.view.update(cx, |view, cx| view.connect_again(cx));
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
