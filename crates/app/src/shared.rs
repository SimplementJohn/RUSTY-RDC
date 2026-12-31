//! One window for every session. Each keeps a window of its own, but only one is on the screen: the next one takes its
//! place, its size and its full screen, and hides it.

use std::rc::Rc;

use gpui_kit::*;
use win::{
    foreground,
    monitors::{self, Monitor},
    window::{self, Look},
};

use crate::{client::Client, handle::Handle, sessions::Open};

/// The names of the preferences.
pub(crate) const SEPARATE: &str = "separate windows";
pub(crate) const INSIDE: &str = "dock in window";

/// Where the window of all is.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    look: Look,
    /// The one it fills in full screen.
    pub monitor: Option<Monitor>,
    /// The window that is there, or 0.
    old: isize,
}

impl Place {
    pub fn of(hwnd: isize) -> Option<Self> {
        let mut look = window::look(hwnd)?;
        let filled = look.fullscreen;
        let monitor = filled.and_then(|(left, top, ..)| {
            let all = monitors::all();
            all.into_iter()
                .find(|monitor| (monitor.left, monitor.top) == (left, top))
        });
        if monitor.is_none() {
            look.fullscreen = None;
        }
        Some(Self {
            look,
            monitor,
            old: hwnd,
        })
    }

    /// From a task.
    pub fn show_instead_of(self, hwnd: isize, old: isize) {
        window::replace(hwnd, self.look, old);
    }

    pub fn show(self) -> Rc<dyn Fn(isize)> {
        Rc::new(move |hwnd| window::replace(hwnd, self.look, self.old))
    }
}

impl Client {
    pub(crate) fn read_modes(&mut self) {
        let on = |name| {
            let store = self.store.as_ref()?;
            Some(store.preference(name)? == "on")
        };
        let (separate, inside) = (on(SEPARATE).unwrap_or(false), on(INSIDE).unwrap_or(true));
        (self.sessions.separate, self.sessions.outside) = (separate, !inside);
    }

    pub(crate) fn save_mode(&self, name: &str, on: bool) {
        let store = self.store.as_ref();
        let saved = store.map(|store| store.set_preference(name, if on { "on" } else { "off" }));
        if let Some(Err(error)) = saved {
            log::warn!("a choice of the dock is not saved: {error}");
        }
    }

    /// Another session is on the screen in its place.
    pub(crate) fn is_hidden(&self, open: &Open, cx: &App) -> bool {
        if self.sessions.separate || open.handle.spans(cx) {
            return false;
        }
        let shares = self.is_side_shown() && self.is_part(open.id, cx);
        !shares && self.sessions.shown != Some(open.id)
    }

    /// The window of all: of one session, or around several.
    fn on_screen(&self, cx: &App) -> Option<isize> {
        if self.is_side_shown() {
            return self.side_window(cx);
        }
        let shown = self.shown().filter(|open| !open.handle.spans(cx));
        shown.map(|open| open.handle.hwnd())
    }

    fn shown(&self) -> Option<&Open> {
        let index = self.sessions.position(self.sessions.shown?)?;
        Some(&self.sessions.open[index])
    }

    /// Before the window closes or another one takes its place. A minimized one keeps the last place it had.
    pub(crate) fn remember_place(&mut self, cx: &App) {
        if let Some(place) = self.on_screen(cx).and_then(Place::of) {
            self.sessions.place = Some(place);
        }
    }

    /// For a session that opens: `None` when it has a place of its own.
    pub(crate) fn place_for_new(&mut self, cx: &App) -> Option<Place> {
        if self.sessions.separate {
            return None;
        }
        self.remember_place(cx);
        let old = self.on_screen(cx)?;
        self.sessions.place.map(|place| Place { old, ..place })
    }

    /// `other`: the one that was in front.
    pub(crate) fn bring(
        &mut self,
        id: u64,
        handle: &Handle,
        other: Option<&Handle>,
        from_below: bool,
        cx: &mut Context<Self>,
    ) {
        if self.is_part(id, cx) {
            return self.bring_part(id, cx);
        }
        let keeps_window = self.sessions.separate || handle.spans(cx) || self.sessions.shown == Some(id);
        if keeps_window {
            return handle.activate(other, from_below, foreground::bring, cx);
        }
        self.remember_place(cx);
        let old = self.on_screen(cx).unwrap_or_default();
        self.show_alone(id);
        let Some(place) = self.sessions.place else {
            let show = move |hwnd| {
                window::set_visible(hwnd, true);
                if old != 0 {
                    window::set_visible(old, false);
                }
            };
            return handle.activate(other, from_below, show, cx);
        };
        handle.set_fullscreen(place.monitor, cx);
        let show = Place { old, ..place }.show();
        handle.activate(other, from_below, move |hwnd| show(hwnd), cx);
    }

    /// The window of all closed with its session, the one that was at `index`: the next one takes its place.
    pub(crate) fn show_neighbour(&mut self, index: usize, cx: &mut Context<Self>) {
        let sessions = &mut self.sessions;
        if sessions.open.is_empty() {
            sessions.place = None;
        }
        if sessions.separate || sessions.shown.is_some() || self.is_side_shown() {
            return;
        }
        let after = index..self.sessions.open.len();
        let next = after
            .chain((0..index).rev())
            .find(|index| !self.sessions.open[*index].handle.spans(cx));
        if let Some(next) = next {
            self.switch(None, next, true, cx);
        }
    }

    /// This session went to full screen or back, or to other monitors.
    pub(crate) fn arranged(&mut self, id: u64, cx: &mut Context<Self>) {
        // Not the one in front: while this one opens, that is still the one it replaces.
        self.settle(Some(id), cx);
        self.cover(cx);
        self.show_dock(cx);
    }

    /// One that left the other monitors shares the window again, and one that went there no longer does.
    fn settle(&mut self, id: Option<u64>, cx: &mut Context<Self>) {
        if self.sessions.separate {
            return;
        }
        if self.shown().is_some_and(|open| open.handle.spans(cx)) {
            self.sessions.shown = None;
        }
        let index = id.and_then(|id| self.sessions.position(id));
        let open = index.map(|index| &self.sessions.open[index]);
        let Some(open) = open.filter(|open| !open.handle.spans(cx)) else {
            return;
        };
        let id = open.id;
        if self.is_part(id, cx) {
            self.sessions.shown = None;
            if let Some(side) = &mut self.sessions.side {
                side.shown = true;
            }
        } else {
            self.show_alone(id);
        }
        self.hide_others(cx);
    }

    /// Those that share the screen come back together later.
    pub(crate) fn show_alone(&mut self, id: u64) {
        self.sessions.shown = Some(id);
        if let Some(side) = &mut self.sessions.side {
            side.shown = false;
        }
    }

    /// Those that share a window hide with it.
    fn hidden_windows(&self, cx: &App) -> Vec<isize> {
        let open = self.sessions.open.iter();
        let hidden = open.filter(|open| self.is_hidden(open, cx) && !self.is_part(open.id, cx));
        let around = self.side_window(cx).filter(|_| !self.is_side_shown());
        let hidden = hidden.map(|open| open.handle.hwnd()).chain(around);
        hidden.filter(|hwnd| *hwnd != 0).collect()
    }

    fn hide_others(&self, cx: &mut Context<Self>) {
        let hidden = self.hidden_windows(cx);
        // Windows calls GPUI back in these.
        cx.spawn(async move |_, _| {
            for hwnd in hidden {
                window::set_visible(hwnd, false);
            }
        })
        .detach();
    }

    pub(crate) fn set_separate(&mut self, on: bool, cx: &mut Context<Self>) {
        self.save_mode(SEPARATE, on);
        if self.sessions.separate == on {
            return;
        }
        if on {
            let hidden = self.hidden_windows(cx);
            cx.spawn(async move |_, _| {
                for (hwnd, steps) in hidden.into_iter().zip(1..) {
                    window::show_beside(hwnd, steps);
                }
            })
            .detach();
            self.sessions.separate = true;
            if let Some(side) = &mut self.sessions.side {
                side.shown = true;
            }
            self.sessions.shown = None;
        } else {
            self.sessions.separate = false;
            self.settle(self.sessions.active, cx);
            if self.sessions.shown.is_none() && !self.sessions.active.is_some_and(|id| self.is_part(id, cx)) {
                // None was in front, or one over several monitors.
                let alone = |open: &&Open| !open.handle.spans(cx) && !self.is_part(open.id, cx);
                let next = self.sessions.open.iter().find(alone).map(|open| open.id);
                match next {
                    Some(next) if !self.is_side_shown() => self.show_alone(next),
                    _ => {}
                }
                self.hide_others(cx);
            }
            self.remember_place(cx);
        }
        self.cover(cx);
        self.show_dock(cx);
    }

    /// The inside of the session in front, or under the mouse, for a dock that is in it.
    pub(crate) fn inside_of_active(&self, cx: &App) -> Option<(isize, Monitor)> {
        if self.sessions.outside {
            return None;
        }
        let hwnd = self.frame_of(self.with_dock(cx)?, cx);
        let (left, top, width, height) = window::client_bounds(hwnd)?;
        let inside = Monitor {
            left,
            top,
            width,
            height,
            primary: false,
            scale: monitors::of_window(hwnd)?.scale,
        };
        Some((hwnd, inside))
    }

    /// Any window of this program.
    pub(crate) fn window_moved(&mut self, hwnd: isize, cx: &mut Context<Self>) {
        if self.on_screen(cx) == Some(hwnd) {
            self.remember_place(cx);
        }
        if self.with_dock(cx).is_none_or(|open| self.frame_of(open, cx) != hwnd) {
            return;
        }
        if let (Some(over), Some(dock)) = (self.inside_of_active(cx), self.sessions.dock.clone()) {
            dock.update(cx, |dock, cx| dock.set_over(Some(over), cx));
        }
    }
}
