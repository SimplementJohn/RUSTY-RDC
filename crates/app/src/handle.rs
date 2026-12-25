//! The window of an open session, whichever protocol it speaks.

use std::sync::Arc;

use gpui_kit::*;
use session::SessionHandle;
use terminal::TerminalHandle;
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

    /// `other`: the one that was in front. Two remote desktops slide over each other.
    pub fn activate(&self, other: Option<&Self>, from_below: bool, cx: &mut App) {
        match self {
            Self::Rdp(handle) => handle.activate(other.and_then(Self::rdp), from_below, cx),
            Self::Ssh(handle) => handle.activate(cx),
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

    pub fn set_can_switch(&self, can_switch: bool, cx: &mut App) {
        match self {
            Self::Rdp(handle) => handle.set_can_switch(can_switch, cx),
            Self::Ssh(handle) => handle.set_can_switch(can_switch, cx),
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
