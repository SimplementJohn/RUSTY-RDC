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
    fn of(hwnd: isize) -> Option<Self> {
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

    /// `maximizes`: the window can be maximized. A remote desktop goes to full screen instead.
    pub fn show(self, maximizes: bool) -> Rc<dyn Fn(isize)> {
        Rc::new(move |hwnd| window::replace(hwnd, self.look, maximizes, self.old))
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
        !self.sessions.separate && self.sessions.shown != Some(open.id) && !open.handle.spans(cx)
    }

    fn shown(&self) -> Option<&Open> {
        let index = self.sessions.position(self.sessions.shown?)?;
        Some(&self.sessions.open[index])
    }

    /// Before the window closes or another one takes its place. A minimized one keeps the last place it had.
    pub(crate) fn remember_place(&mut self, cx: &App) {
        let shown = self.shown().filter(|open| !open.handle.spans(cx));
        if let Some(place) = shown.and_then(|open| Place::of(open.handle.hwnd())) {
            self.sessions.place = Some(place);
        }
    }

    /// For a session that opens: `None` when it has a place of its own.
    pub(crate) fn place_for_new(&mut self, cx: &App) -> Option<Place> {
        if self.sessions.separate {
            return None;
        }
        self.remember_place(cx);
        let old = self.shown()?.handle.hwnd();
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
        let keeps_window = self.sessions.separate || handle.spans(cx) || self.sessions.shown == Some(id);
        if keeps_window {
            return handle.activate(other, from_below, foreground::bring, cx);
        }
        self.remember_place(cx);
        let old = self.shown().map_or(0, |open| open.handle.hwnd());
        self.sessions.shown = Some(id);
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
        let show = Place { old, ..place }.show(handle.is_ssh());
        handle.activate(other, from_below, move |hwnd| show(hwnd), cx);
    }

    /// The window of all closed with its session, the one that was at `index`: the next one takes its place.
    pub(crate) fn show_neighbour(&mut self, index: usize, cx: &mut Context<Self>) {
        let sessions = &mut self.sessions;
        if sessions.open.is_empty() {
            sessions.place = None;
        }
        if sessions.separate || sessions.shown.is_some() {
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

    /// A session went to full screen or back, or to other monitors.
    pub(crate) fn arranged(&mut self, cx: &mut Context<Self>) {
        self.settle(cx);
        self.cover(cx);
        self.show_dock(cx);
    }

    /// One that left the other monitors shares the window again, and one that went there no longer does.
    fn settle(&mut self, cx: &mut Context<Self>) {
        if self.sessions.separate {
            return;
        }
        if self.shown().is_some_and(|open| open.handle.spans(cx)) {
            self.sessions.shown = None;
        }
        let active = self.sessions.active.and_then(|id| self.sessions.position(id));
        let active = active.map(|index| &self.sessions.open[index]);
        let Some(active) = active.filter(|open| !open.handle.spans(cx)) else {
            return;
        };
        self.sessions.shown = Some(active.id);
        self.hide_others(cx);
    }

    fn hide_others(&self, cx: &mut Context<Self>) {
        let open = self.sessions.open.iter();
        let hidden: Vec<_> = open
            .filter(|open| self.is_hidden(open, cx))
            .map(|open| open.handle.hwnd())
            .filter(|hwnd| *hwnd != 0)
            .collect();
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
            let open = self.sessions.open.iter();
            let hidden: Vec<_> = open
                .filter(|open| self.is_hidden(open, cx))
                .map(|open| open.handle.hwnd())
                .filter(|hwnd| *hwnd != 0)
                .collect();
            cx.spawn(async move |_, _| {
                for (hwnd, steps) in hidden.into_iter().zip(1..) {
                    window::show_beside(hwnd, steps);
                }
            })
            .detach();
            self.sessions.separate = true;
            self.sessions.shown = None;
        } else {
            self.sessions.separate = false;
            self.settle(cx);
            if self.sessions.shown.is_none() {
                // None was in front, or one over several monitors.
                let alone = |open: &&Open| !open.handle.spans(cx);
                self.sessions.shown = self.sessions.open.iter().find(alone).map(|open| open.id);
                self.hide_others(cx);
            }
            self.remember_place(cx);
        }
        self.cover(cx);
        self.show_dock(cx);
    }

    /// The inside of the session in front, or under the mouse, for a dock that is in it.
    pub(crate) fn inside_of_active(&self) -> Option<Monitor> {
        if self.sessions.outside {
            return None;
        }
        let index = self.sessions.position(self.sessions.with_dock()?)?;
        let hwnd = self.sessions.open[index].handle.hwnd();
        let (left, top, width, height) = window::client_bounds(hwnd)?;
        Some(Monitor {
            left,
            top,
            width,
            height,
            primary: false,
            scale: monitors::of_window(hwnd)?.scale,
        })
    }

    /// Any window of this program.
    pub(crate) fn window_moved(&mut self, hwnd: isize, cx: &mut Context<Self>) {
        if self.shown().is_some_and(|open| open.handle.hwnd() == hwnd) {
            self.remember_place(cx);
        }
        let active = self.sessions.with_dock().and_then(|id| self.sessions.position(id));
        if active.is_none_or(|index| self.sessions.open[index].handle.hwnd() != hwnd) {
            return;
        }
        if let (Some(over), Some(dock)) = (self.inside_of_active(), self.sessions.dock.clone()) {
            dock.update(cx, |dock, cx| dock.set_over(Some(over), cx));
        }
    }
}
