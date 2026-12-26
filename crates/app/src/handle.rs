//! The window of an open session, whichever protocol it speaks.

use std::sync::Arc;

use gpui_kit::*;
use session::SessionHandle;
use terminal::TerminalHandle;
use ui_kit::part::Part;
use win::monitors::Monitor;

use crate::texts;

#[derive(Clone)]
pub(crate) enum Handle {
    Rdp(SessionHandle),
    Ssh(TerminalHandle),
}

impl Handle {
    pub fn is_ssh(&self) -> bool {
        matches!(self, Self::Ssh(_))
    }

    /// For what only a remote desktop can do.
    pub fn rdp(&self) -> Option<&SessionHandle> {
        match self {
            Self::Rdp(handle) => Some(handle),
            Self::Ssh(_) => None,
        }
    }

    /// For what only a terminal can do.
    pub fn ssh(&self) -> Option<&TerminalHandle> {
        match self {
            Self::Ssh(handle) => Some(handle),
            Self::Rdp(_) => None,
        }
    }

    pub fn hwnd(&self) -> isize {
        match self {
            Self::Rdp(handle) => handle.hwnd(),
            Self::Ssh(handle) => handle.hwnd(),
        }
    }

    pub fn windows(&self, cx: &App) -> Vec<isize> {
        match self {
            Self::Rdp(handle) => handle.windows(cx),
            Self::Ssh(handle) => handle.windows(),
        }
    }

    /// `other`: the one that was in front. Two remote desktops slide over each other. `show` brings the window to the
    /// front, given as its number.
    pub fn activate(&self, other: Option<&Self>, from_below: bool, show: impl FnOnce(isize) + 'static, cx: &mut App) {
        match self {
            Self::Rdp(handle) => handle.activate(other.and_then(Self::rdp), from_below, show, cx),
            Self::Ssh(handle) => handle.activate(show, cx),
        }
    }

    pub fn minimize(&self, cx: &mut App) {
        match self {
            Self::Rdp(handle) => handle.minimize(cx),
            Self::Ssh(handle) => handle.minimize(cx),
        }
    }

    pub fn close(&self, cx: &mut App) {
        match self {
            Self::Rdp(handle) => handle.close(cx),
            Self::Ssh(handle) => handle.close(cx),
        }
    }

    pub fn set_covered(&self, covered: bool, cx: &mut App) {
        match self {
            Self::Rdp(handle) => handle.set_covered(covered, cx),
            Self::Ssh(handle) => handle.set_covered(covered, cx),
        }
    }

    pub fn only_monitor(&self, cx: &App) -> Option<Monitor> {
        match self {
            Self::Rdp(handle) => handle.only_monitor(cx),
            Self::Ssh(handle) => handle.only_monitor(cx),
        }
    }

    /// One desktop over several monitors, each with a window.
    pub fn spans(&self, cx: &App) -> bool {
        self.rdp().is_some_and(|handle| handle.spans(cx))
    }

    /// Takes the full screen of the window it replaces, on this monitor, or its lack of it. The caller moves the window.
    pub fn set_fullscreen(&self, on: Option<Monitor>, cx: &mut App) {
        match self {
            Self::Rdp(handle) => handle.set_fullscreen(on, cx),
            Self::Ssh(handle) => handle.set_fullscreen(on.is_some(), cx),
        }
    }

    /// While it shares the screen with others.
    pub fn set_part(&self, part: Option<Part>, cx: &mut App) {
        match self {
            Self::Rdp(handle) => handle.set_part(part, cx),
            Self::Ssh(handle) => handle.set_part(part, cx),
        }
    }

    pub fn set_tiles(&self, tiles: usize, cx: &mut App) {
        match self {
            Self::Rdp(handle) => handle.set_tiles(tiles, cx),
            Self::Ssh(handle) => handle.set_tiles(tiles, cx),
        }
    }

    pub fn preview(&self, most: (u32, u32), cx: &App) -> Option<Arc<RenderImage>> {
        match self {
            Self::Rdp(handle) => handle.preview(most, cx),
            Self::Ssh(handle) => handle.preview(most, cx),
        }
    }

    /// `name`: of the server.
    pub fn set_name(&self, name: &str, cx: &mut App) {
        match self {
            Self::Rdp(handle) => handle.set_title(texts::session_title(name).into(), cx),
            Self::Ssh(handle) => handle.set_title(texts::terminal_title(name).into(), cx),
        }
    }
}
