//! The split screen: up to four sessions side by side in one window. Each keeps its own window, which `win::group` holds
//! there. The user starts it from the dock, and moves the sessions with the mouse.

use std::rc::Rc;

use gpui_kit::*;
use split::{Dragged, Item, Layout, MOST, Split, SplitEvent, Target, Zone, is_on_bin, part_of};
use ui_kit::{i18n::tr, part::Part};
use win::{foreground, group, monitors, monitors::Monitor, window};

use crate::{
    client::{Client, answer},
    sessions::Open,
    shared::Place,
    texts,
};

/// While the user holds a button of the mouse, and until Windows has given the keyboard.
const LOOK: std::time::Duration = std::time::Duration::from_millis(30);

pub(crate) struct Side {
    pub view: Entity<Split>,
    /// `false` while a single session has the window of all.
    pub shown: bool,
}

/// Where a session that is dragged would land.
struct Landing {
    over: Monitor,
    /// `None` on the bin.
    layout: Option<(Layout, Zone)>,
    bin: bool,
}

impl Client {
    /// It shares the screen with others, also while a single one hides them all.
    pub(crate) fn is_part(&self, id: u64, cx: &App) -> bool {
        let side = self.sessions.side.as_ref();
        side.is_some_and(|side| side.view.read(cx).contains(id))
    }

    pub(crate) fn is_side_shown(&self) -> bool {
        self.sessions.side.as_ref().is_some_and(|side| side.shown)
    }

    /// The window around them, 0 until it is there.
    pub(crate) fn side_window(&self, cx: &App) -> Option<isize> {
        let side = self.sessions.side.as_ref()?;
        Some(side.view.read(cx).hwnd()).filter(|hwnd| *hwnd != 0)
    }

    /// The window the session is in: its own, or that of all of them.
    pub(crate) fn frame_of(&self, open: &Open, cx: &App) -> isize {
        let around = self.side_window(cx).filter(|_| self.is_part(open.id, cx));
        around.unwrap_or_else(|| open.handle.hwnd())
    }

    fn part(&self, id: u64) -> Option<&Open> {
        Some(&self.sessions.open[self.sessions.position(id)?])
    }

    /// For the menu of the dock. `None` when it is not possible.
    pub(crate) fn split_state(&self, open: &Open, cx: &App) -> Option<bool> {
        if !group::WORKS || self.sessions.open.len() < 2 || open.handle.hwnd() == 0 {
            return None;
        }
        Some(self.is_part(open.id, cx) && self.is_side_shown())
    }

    // What the user asks for.

    /// From the menu: with the session that is shown, where there is room.
    pub(crate) fn split_with(&mut self, id: u64, cx: &mut Context<Self>) {
        if self.is_side_shown() {
            let Some(side) = &self.sessions.side else { return };
            let layout = side.view.read(cx).layout();
            if layout.is_full() && !layout.contains(id) {
                let text = tr(
                    "L’écran partagé contient déjà quatre sessions. Glissez celle-ci sur l’une d’elles pour prendre sa place.",
                    "The split screen already has four sessions. Drag this one onto one of them to take its place.",
                );
                debug_assert_eq!(MOST, 4);
                return self.tell(text, cx);
            }
            return self.set_side(layout.with(id), id, cx);
        }
        let sessions = &self.sessions;
        let mut others = [sessions.shown, sessions.active].into_iter().flatten();
        let other = others.find(|other| *other != id && sessions.position(*other).is_some());
        // It is the one that is shown: with the next one of the dock.
        let next = || {
            let at = sessions.position(id)?;
            let after = sessions.open[at + 1..].iter().chain(&sessions.open[..at]);
            after.map(|open| open.id).next()
        };
        if let Some(other) = other.or_else(next) {
            self.set_side(Layout::pair(other, id), id, cx);
        }
    }

    /// Back to the dock. It stays connected.
    pub(crate) fn unsplit(&mut self, id: u64, cx: &mut Context<Self>) {
        let Some(side) = self.sessions.side.as_ref().filter(|_| self.is_part(id, cx)) else {
            return;
        };
        let layout = side.view.read(cx).layout();
        match layout.without(id) {
            // They stay where they are, behind the one that has the window of all.
            Some(rest) if !self.is_side_shown() => {
                let items = self.side_items(&rest);
                side.view.update(cx, |view, cx| view.set(rest, items, cx));
            }
            Some(rest) => {
                let active = self.sessions.active.filter(|active| rest.contains(*active));
                let active = active.unwrap_or_else(|| rest.ids()[0]);
                self.set_side(rest, active, cx);
            }
            None => {
                let last = layout.ids().into_iter().find(|other| *other != id);
                self.end_side(last, cx);
            }
        }
    }

    /// The session with this window is over. Returns whether it was one of them.
    pub(crate) fn part_ended(&mut self, id: u64, cx: &mut Context<Self>) -> bool {
        let was = self.is_part(id, cx);
        self.unsplit(id, cx);
        was
    }

    /// The mouse holds a session. `false`: over the dock again.
    pub(crate) fn carry(&mut self, id: u64, on: bool, cx: &mut Context<Self>) {
        let landing = self.landing(id, cx).filter(|_| on);
        let dragged = landing.and_then(|landing| {
            let open = self.part(id)?;
            let face = self.face_of(Some(id), open.server.as_deref()).unwrap_or_default();
            Some(Dragged {
                face,
                over: landing.over,
                zone: landing.layout.map(|(layout, zone)| layout.target(id, zone)),
                bin: landing.bin,
            })
        });
        if dragged.is_none() && self.sessions.target.is_none() {
            return;
        }
        let target = self.sessions.target.get_or_insert_with(|| Target::open(cx));
        target.update(cx, |target, cx| target.show(dragged, cx));
    }

    pub(crate) fn drop_carried(&mut self, id: u64, cx: &mut Context<Self>) {
        self.carry(id, false, cx);
        let Some(landing) = self.landing(id, cx) else { return };
        match landing.layout {
            Some((layout, zone)) => self.set_side(layout.dropped(id, zone), id, cx),
            None => self.unsplit(id, cx),
        }
    }

    fn landing(&self, id: u64, cx: &App) -> Option<Landing> {
        let inside = |hwnd: isize| {
            if foreground::is_minimized(hwnd) {
                return None;
            }
            let (left, top, width, height) = window::client_bounds(hwnd)?;
            let over = Monitor {
                left,
                top,
                width,
                height,
                primary: false,
                scale: monitors::of_window(hwnd)?.scale,
            };
            Some((over, part_of(over)?))
        };
        if self.is_side_shown()
            && let Some(side) = &self.sessions.side
            && let Some((over, at)) = self.side_window(cx).and_then(inside)
        {
            let layout = side.view.read(cx).layout();
            let bin = layout.contains(id);
            let on_bin = bin && is_on_bin(over);
            let zone = layout.zone_at(at);
            return Some(Landing {
                over,
                layout: (!on_bin).then_some((layout, zone)),
                bin,
            });
        }
        // Over a single one: the left half, or the right one.
        let sessions = &self.sessions;
        let mut under: Vec<_> = sessions.open.iter().collect();
        under.retain(|open| open.id != id && !self.is_hidden(open, cx) && !self.is_part(open.id, cx));
        under.sort_by_key(|open| Some(open.id) != sessions.active);
        let found = under
            .into_iter()
            .find_map(|open| Some((open.id, inside(open.handle.hwnd())?)));
        let (other, (over, at)) = found?;
        let column = usize::from(at.0 >= 0.5);
        Some(Landing {
            over,
            layout: Some((Layout::beside(other, id, column), Zone::Half(column))),
            bin: false,
        })
    }

    // The window around them.

    /// These share the screen from now on, and `active` gets the keyboard.
    fn set_side(&mut self, layout: Layout, active: u64, cx: &mut Context<Self>) {
        let ids = layout.ids();
        let there = |id: &u64| self.part(*id).filter(|open| open.handle.hwnd() != 0);
        if !ids.iter().all(|id| there(id).is_some()) {
            return;
        }
        if ids.iter().filter_map(there).any(|open| open.handle.spans(cx)) {
            let text = tr(
                "Cette session utilise plusieurs écrans. Ramenez-la sur un seul pour l’écran partagé.",
                "This session uses several monitors. Bring it back to one for the split screen.",
            );
            return self.tell(text, cx);
        }
        // Before the windows change. In windows of their own, it takes the place of the one that was there.
        let place = if self.is_side_shown() {
            None
        } else if self.sessions.separate {
            let other = ids.iter().copied().find(|id| *id != active).unwrap_or(active);
            there(&other).and_then(|open| Place::of(open.handle.hwnd()))
        } else {
            self.remember_place(cx);
            self.sessions.place
        };
        let old = self
            .sessions
            .side
            .as_ref()
            .map(|side| side.view.read(cx).layout().ids());
        let old = old.unwrap_or_default();
        let items = self.side_items(&layout);
        let (view, opening) = match &self.sessions.side {
            Some(side) => {
                side.view.update(cx, |view, cx| view.set(layout, items, cx));
                (side.view.clone(), None)
            }
            None => {
                let (view, opening) = Split::open(layout, items, cx);
                cx.subscribe(&view, |this, _, event, cx| this.side_event(event, cx))
                    .detach();
                (view, Some(opening))
            }
        };
        let full = place.map(|place| place.monitor.is_some());
        if let Some(full) = full {
            view.update(cx, |view, cx| view.set_fullscreen(full, cx));
        }
        self.sessions.side = Some(Side {
            view: view.clone(),
            shown: true,
        });
        let covered = self.sessions.shown.take();
        let covered = covered.filter(|id| !ids.contains(id)).and_then(|id| self.part(id));
        let covered = covered.map_or(0, |open| open.handle.hwnd());
        self.sessions.active = Some(active);
        let hwnds = |ids: Vec<u64>| -> Vec<isize> {
            let open = ids.iter().filter_map(|id| self.part(*id));
            open.map(|open| open.handle.hwnd()).filter(|hwnd| *hwnd != 0).collect()
        };
        let left = hwnds(old.iter().copied().filter(|id| !ids.contains(id)).collect());
        for id in old.iter().filter(|id| !ids.contains(id)) {
            if let Some(open) = self.part(*id) {
                open.handle.set_part(None, cx);
            }
        }
        self.tell_parts(cx);
        let separate = self.sessions.separate;
        cx.spawn(async move |this, cx| {
            if let Some(opening) = opening
                && opening.await.is_none()
            {
                _ = this.update(cx, |this, cx| this.end_side(Some(active), cx));
                return;
            }
            for hwnd in left {
                group::leave(hwnd);
                if separate {
                    window::set_visible(hwnd, true);
                }
            }
            // It may have changed, or ended, while the window opened.
            let now = this.update(cx, |this, cx| {
                let side = this.sessions.side.as_ref().filter(|side| side.view == view)?;
                let split = side.view.read(cx);
                let ids = split.layout().ids();
                let open = ids.iter().filter_map(|id| this.part(*id));
                let parts: Vec<_> = open.map(|open| open.handle.hwnd()).filter(|hwnd| *hwnd != 0).collect();
                Some((split.hwnd(), split.arrange(), parts))
            });
            let Ok(Some((host, arrange, parts))) = now else { return };
            if host == 0 {
                return;
            }
            for part in parts {
                if !group::is_in(part, host) {
                    group::join(part, host);
                }
            }
            group::set(host, arrange);
            match place {
                Some(place) => place.show_instead_of(host, covered),
                None => {
                    if foreground::is_minimized(host) {
                        foreground::bring(host);
                    }
                    window::set_visible(host, true);
                }
            }
            group::show(host);
            _ = this.update(cx, |this, cx| {
                this.focus_part(cx);
                this.side_changed(cx);
            });
        })
        .detach();
        self.side_changed(cx);
    }

    fn side_items(&self, layout: &Layout) -> Vec<Item> {
        let ids = layout.ids().into_iter();
        ids.filter_map(|id| {
            let open = self.part(id)?;
            Some(Item {
                id,
                hwnd: open.handle.hwnd(),
                name: open.name.clone().into(),
                face: self.face_of(Some(id), open.server.as_deref()).unwrap_or_default(),
            })
        })
        .collect()
    }

    /// What each of them must know of the window around it.
    fn tell_parts(&self, cx: &mut Context<Self>) {
        let Some(side) = &self.sessions.side else { return };
        let view = side.view.read(cx);
        let (ids, fullscreen) = (view.layout().ids(), view.is_fullscreen());
        let toggled = side.view.downgrade();
        let toggle: Rc<dyn Fn(&mut App)> = Rc::new(move |cx| {
            _ = toggled.update(cx, |view, cx| view.toggle_fullscreen(cx));
        });
        for open in ids.into_iter().filter_map(|id| self.part(id)) {
            open.handle.set_fullscreen(None, cx);
            let toggle = toggle.clone();
            open.handle.set_part(Some(Part { fullscreen, toggle }), cx);
        }
    }

    /// `last` stays, in the place of the window around it.
    fn end_side(&mut self, last: Option<u64>, cx: &mut Context<Self>) {
        let was_shown = self.is_side_shown();
        if was_shown {
            self.remember_place(cx);
        }
        let place = self.sessions.place;
        let Some(side) = self.sessions.side.take() else { return };
        let ids = side.view.read(cx).layout().ids();
        let open: Vec<_> = ids.into_iter().filter_map(|id| self.part(id)).collect();
        for open in &open {
            open.handle.set_part(None, cx);
        }
        let left: Vec<_> = open
            .iter()
            .map(|open| open.handle.hwnd())
            .filter(|hwnd| *hwnd != 0)
            .collect();
        let separate = self.sessions.separate;
        cx.spawn(async move |this, cx| {
            // Before the window around them closes: Windows would close them with it.
            for hwnd in left {
                group::leave(hwnd);
                if separate {
                    window::set_visible(hwnd, true);
                }
            }
            _ = this.update(cx, |this, cx| {
                // Unless the user went to another one meanwhile.
                let free = this.sessions.shown.is_none() && !this.is_side_shown();
                if let Some(last) = last.filter(|_| was_shown && free) {
                    this.sessions.place = place;
                    this.switch_to(last, cx);
                }
                side.view.update(cx, |view, cx| view.close(cx));
            });
        })
        .detach();
        self.side_changed(cx);
    }

    /// All of them, with the keyboard for this one.
    pub(crate) fn bring_part(&mut self, id: u64, cx: &mut Context<Self>) {
        self.sessions.active = Some(id);
        let Some(host) = self.side_window(cx) else { return };
        if self.is_side_shown() {
            cx.spawn(async move |this, cx| {
                if foreground::is_minimized(host) {
                    foreground::bring(host);
                }
                _ = this.update(cx, |this, cx| this.focus_part(cx));
            })
            .detach();
            return self.side_changed(cx);
        }
        self.remember_place(cx);
        let place = self.sessions.place;
        let old = self.sessions.shown.take().and_then(|id| self.part(id));
        let old = old.map_or(0, |open| open.handle.hwnd());
        if let Some(side) = &mut self.sessions.side {
            side.shown = true;
            let full = place.is_some_and(|place| place.monitor.is_some());
            side.view.update(cx, |view, cx| view.set_fullscreen(full, cx));
        }
        self.tell_parts(cx);
        cx.spawn(async move |this, cx| {
            match place {
                Some(place) => place.show_instead_of(host, old),
                None => {
                    window::set_visible(host, true);
                    if old != 0 {
                        window::set_visible(old, false);
                    }
                }
            }
            _ = this.update(cx, |this, cx| this.focus_part(cx));
        })
        .detach();
        self.side_changed(cx);
    }

    /// The keyboard goes to the active one.
    fn focus_part(&self, cx: &mut Context<Self>) {
        let active = self.sessions.active.filter(|id| self.is_part(*id, cx));
        if let Some(open) = active.and_then(|id| self.part(id)) {
            let hwnd = open.handle.hwnd();
            cx.spawn(async move |_, _| foreground::bring(hwnd)).detach();
        }
    }

    /// The window around them came to the front: it has no use for the keyboard. Not while the user moves it.
    pub(crate) fn pass_keyboard(&self, cx: &mut Context<Self>) {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(LOOK).await;
                if !group::is_held() {
                    break;
                }
            }
            _ = this.update(cx, |this, cx| {
                let host = this.side_window(cx);
                if host == Some(foreground::window()) && !host.is_some_and(foreground::is_minimized) {
                    if !this.sessions.active.is_some_and(|id| this.is_part(id, cx)) {
                        let side = this.sessions.side.as_ref();
                        this.sessions.active = side.map(|side| side.view.read(cx).layout().ids()[0]);
                    }
                    this.focus_part(cx);
                }
            });
        })
        .detach();
    }

    /// Lights the title of the window, and the frame of the one that has the keyboard.
    pub(crate) fn light_side(&self, cx: &mut Context<Self>) {
        let Some(side) = &self.sessions.side else { return };
        let (view, host) = (side.view.clone(), side.view.read(cx).hwnd());
        let active = self.sessions.active.filter(|id| self.is_part(*id, cx));
        view.update(cx, |view, cx| view.set_active(active, cx));
        let front = foreground::window();
        let lit = active
            .and_then(|id| self.part(id))
            .is_some_and(|open| open.handle.windows(cx).contains(&front));
        if host != 0 {
            cx.spawn(async move |_, _| group::light(host, lit)).detach();
        }
    }

    fn side_changed(&self, cx: &mut Context<Self>) {
        self.light_side(cx);
        self.cover(cx);
        self.show_dock(cx);
    }

    fn side_event(&mut self, event: &SplitEvent, cx: &mut Context<Self>) {
        match event {
            SplitEvent::Activate(id) => self.switch_to(*id, cx),
            SplitEvent::Remove(id) => self.unsplit(*id, cx),
            SplitEvent::Carry(id) => self.carry(*id, true, cx),
            SplitEvent::Drop(id) => self.drop_carried(*id, cx),
            SplitEvent::Arranged => {
                self.tell_parts(cx);
                self.side_changed(cx);
            }
            SplitEvent::Close => self.close_side(cx),
        }
    }

    /// It would end several sessions at once: the user is asked first.
    fn close_side(&mut self, cx: &mut Context<Self>) {
        let Some(side) = &self.sessions.side else { return };
        let ids = side.view.read(cx).layout().ids();
        let text = tr(
            "Voulez-vous déconnecter les {} sessions de l’écran partagé ?",
            "Do you want to disconnect the {} sessions of the split screen?",
        );
        let text = text.replace("{}", &ids.len().to_string());
        let host = side.view.read(cx).hwnd();
        let done = answer(cx, move |this: &mut Self, yes: Option<()>, cx| {
            let ids = ids.into_iter().filter(|_| yes.is_some());
            for handle in ids
                .filter_map(|id| Some(this.part(id)?.handle.clone()))
                .collect::<Vec<_>>()
            {
                cx.defer(move |cx| handle.close(cx));
            }
        });
        dialogs::confirm(host, texts::title(), &text, done, cx);
    }
}
