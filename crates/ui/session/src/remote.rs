//! What the windows of a session share, and their life from the first to the last.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::PoisonError,
    time::{Duration, Instant},
};

use engine::{Desktop, Event, Failure, FailureKind, Pointer, Session};
use gpui_kit::*;
use tokio::sync::mpsc;
use ui_kit::{bar, part::Part};
use win::monitors::{self, Monitor};

use crate::{
    Ended, Options,
    input::Toggle,
    native::{self, Cursor, CursorImage},
    picture::Picture,
    pins::Pins,
    placement::{Placement, desktop_over, extent},
    stats::{Facts, History},
    switch::Slide,
    view::SessionView,
};

/// A server that did not take every monitor by then will not. One without the channel for it takes a new connection.
const MONITORS_PATIENCE: Duration = Duration::from_secs(25);

/// When the desktop's size is not known yet.
const DEFAULT_SIZE: (u32, u32) = (1024, 768);

pub struct Remote {
    pub session: Rc<Session>,
    pub options: Options,
    pub picture: Picture,
    pub cursor: Rc<RefCell<Cursor>>,
    pub toggle: mpsc::UnboundedSender<Toggle>,
    pub fullscreen: bool,
    /// Of a split screen, which goes to full screen as a whole.
    pub part: Option<Part>,
    /// Attempt and maximum, while the connection is lost.
    pub reconnecting: Option<(u32, u32)>,
    pub round_trip: Option<u32>,
    /// While another session leaves the screen for this one.
    pub slide: Option<Slide>,
    /// Behind another session: nobody sees it.
    pub covered: bool,
    /// How many the dock has.
    pub tiles: usize,
    bandwidth: Option<u32>,
    reconnections: u32,
    started: Instant,
    /// This computer has several monitors.
    several_monitors: bool,
    /// The panel is open.
    stats_open: bool,
    /// While something shows them: the panel, or a chart that stays.
    stats: Option<OpenStats>,
    /// The first is the main one. The others exist with several monitors only.
    windows: Vec<OpenWindow>,
    main_hwnd: Rc<Cell<isize>>,
    /// Physical size and scale last asked for.
    pub(crate) asked: Option<(u32, u32, u32)>,
    /// The monitors it used before, the first is the one that stays. The server shows them all until it follows.
    left: Vec<Monitor>,
    /// The next size matters even to a server that has to be connected to again for it.
    insist: bool,
    /// The windows have their first place.
    placed: bool,
    ended: Option<Ended>,
    _opening: Option<Task<()>>,
    _patience: Option<Task<()>>,
    _toggles: Task<()>,
    _closed: Subscription,
}

struct OpenStats {
    history: Rc<RefCell<History>>,
    /// Stops the measures when it goes.
    _measures: Task<()>,
}

struct OpenWindow {
    handle: AnyWindowHandle,
    hwnd: isize,
    monitor: Option<Monitor>,
}

impl Remote {
    pub fn new(
        session: Rc<Session>,
        mut options: Options,
        main_hwnd: Rc<Cell<isize>>,
        ended: Ended,
        cx: &mut Context<Self>,
    ) -> Self {
        // The main window, with the connection bar, is on the primary monitor.
        options.monitors.sort_by_key(|monitor| !monitor.primary);
        let (toggle, mut toggles) = mpsc::unbounded_channel();
        let this = cx.weak_entity();
        let mut picture = Picture::default();
        // The first changes may be announced already.
        picture.mark_stale();
        Self {
            session,
            fullscreen: !options.monitors.is_empty(),
            part: None,
            picture,
            cursor: Rc::default(),
            toggle,
            reconnecting: None,
            round_trip: None,
            slide: None,
            covered: false,
            tiles: 0,
            bandwidth: None,
            reconnections: 0,
            started: Instant::now(),
            several_monitors: (options.all_monitors)().len() > 1,
            stats_open: false,
            stats: None,
            windows: Vec::new(),
            main_hwnd,
            asked: None,
            left: Vec::new(),
            insist: false,
            placed: false,
            ended: Some(ended),
            _opening: None,
            _patience: None,
            _toggles: cx.spawn(async move |this, cx| {
                while let Some(toggle) = toggles.recv().await {
                    let ran = this.update(cx, |remote, cx| match toggle {
                        Toggle::Fullscreen => remote.toggle_fullscreen(cx),
                        Toggle::Stats => remote.toggle_stats(cx),
                        Toggle::Switch(tile) => {
                            // It reads this session.
                            let switch = remote.options.switch.clone();
                            cx.defer(move |cx| switch(tile, cx));
                        }
                        // As mstsc does.
                        Toggle::Maximized if !remote.fullscreen => remote.toggle_fullscreen(cx),
                        Toggle::Maximized => {}
                    });
                    if ran.is_err() {
                        break;
                    }
                }
            }),
            options,
            // However a window goes, the session goes with it.
            _closed: cx.on_window_closed(move |cx, id| {
                _ = this.update(cx, |remote, cx| {
                    if remote.windows.iter().any(|window| window.handle.window_id() == id) {
                        remote.finish(None, cx);
                    }
                });
            }),
        }
    }

    pub fn set_part(&mut self, part: Option<Part>, cx: &mut Context<Self>) {
        self.part = part;
        cx.notify();
    }

    /// Alone, or with others.
    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen || self.part.as_ref().is_some_and(|part| part.fullscreen)
    }

    pub fn set_title(&mut self, title: SharedString, cx: &mut Context<Self>) {
        for window in &self.windows {
            _ = window.handle.update(cx, |_, window, _| window.set_window_title(&title));
        }
        self.options.title = title;
        cx.notify();
    }

    pub fn open_windows(&mut self, cx: &mut Context<Self>) {
        let monitors: Vec<_> = if self.options.monitors.is_empty() {
            vec![None]
        } else {
            self.options.monitors.iter().copied().map(Some).collect()
        };
        // The main one is there already when the user adds the other monitors.
        let there = self.windows.len();
        self.placed = false;
        // For the charts that stay on the screen.
        self.measure(cx);
        let remote = cx.entity();
        self._opening = Some(cx.spawn(async move |_, cx| {
            for (index, monitor) in monitors.into_iter().enumerate().skip(there) {
                let opened = cx.update(|cx| {
                    let options = window_options(remote.read(cx).options.title.clone());
                    let remote = remote.clone();
                    cx.open_window(options, move |window, cx| {
                        let hwnd = win::window::hwnd(window);
                        // Known at once, so that `finish` closes it whatever happens.
                        remote.update(cx, |remote, _| {
                            if index == 0 {
                                remote.main_hwnd.set(hwnd);
                            }
                            remote.windows.push(OpenWindow {
                                handle: window.window_handle(),
                                hwnd,
                                monitor,
                            });
                        });
                        cx.new(|cx| SessionView::new(remote, index, hwnd, window, cx))
                    })
                });
                if let Err(error) = opened.await {
                    let failure = Failure {
                        kind: FailureKind::Protocol,
                        detail: format!("cannot open the window: {error:#}"),
                    };
                    return cx.update(|cx| remote.update(cx, |remote, cx| remote.finish(Some(failure), cx)));
                }
            }
            let (layout, size, show) = cx.update(|cx| {
                let remote = remote.read(cx);
                (remote.layout(), remote.first_window_size(), remote.options.show.clone())
            });
            if there == 0 {
                layout.dress();
                match (show, layout.windows.first()) {
                    (Some(show), Some(&(main, _))) => show(main),
                    _ => layout.show(size),
                }
            } else {
                layout.dress();
                layout.apply();
            }
            cx.update(|cx| {
                remote.update(cx, |remote, cx| {
                    remote.placed = true;
                    remote.tell_arranged(cx);
                    cx.notify();
                })
            });
        }));
    }

    /// In physical pixels. For full screen, the size of the window the user can go back to.
    fn first_window_size(&self) -> (u32, u32) {
        if let Some(monitor) = self.options.monitors.first() {
            return (monitor.width * 4 / 5, monitor.height * 4 / 5);
        }
        let framebuffer = self.session.framebuffer();
        let size = framebuffer.lock().unwrap_or_else(PoisonError::into_inner).size();
        if size == (0, 0) { DEFAULT_SIZE } else { size }
    }

    fn layout(&self) -> Layout {
        Layout {
            windows: self
                .windows
                .iter()
                .map(|window| (window.hwnd, window.monitor))
                .collect(),
            fullscreen: self.fullscreen,
        }
    }

    pub fn hwnds(&self) -> Vec<isize> {
        self.windows.iter().map(|window| window.hwnd).collect()
    }

    pub fn main(&self) -> isize {
        self.main_hwnd.get()
    }

    /// The one it fills, when it fills one.
    pub fn only_monitor(&self) -> Option<Monitor> {
        if !self.placed || !self.fullscreen || self.spans() {
            return None;
        }
        self.windows.first()?.monitor.or_else(|| self.current_monitor())
    }

    #[cfg(test)]
    pub fn window_count(&self) -> usize {
        self.windows.len()
    }

    pub fn can_span(&self) -> bool {
        self.several_monitors
    }

    /// A place in the main window, on the screens of this computer. For full screen, where the window is a monitor.
    pub fn on_screen(&self, (x, y): (f32, f32)) -> Option<(i32, i32)> {
        let monitor = self.windows.first()?.monitor.or_else(|| self.current_monitor())?;
        Some((monitor.left + x as i32, monitor.top + y as i32))
    }

    /// Where the main window is, among the monitors of this computer.
    fn current_monitor(&self) -> Option<Monitor> {
        let found = monitors::of_window(self.windows.first()?.hwnd)?;
        let same = |monitor: &Monitor| (monitor.left, monitor.top) == (found.left, found.top);
        Some((self.options.all_monitors)().into_iter().find(same).unwrap_or(found))
    }

    /// The session on every monitor of this computer, or only on the one with the connection bar.
    pub fn toggle_all_monitors(&mut self, cx: &mut Context<Self>) {
        if !self.placed || !self.fullscreen {
            return;
        }
        if self.spans() {
            return self.use_one_monitor(cx);
        }
        let mut all = (self.options.all_monitors)();
        self.several_monitors = all.len() > 1;
        let Some(current) = self.windows[0].monitor.or_else(|| self.current_monitor()) else {
            return;
        };
        cx.notify();
        if !self.several_monitors {
            return;
        }
        // The main window stays where it is.
        all.sort_by_key(|monitor| (monitor.left, monitor.top) != (current.left, current.top));
        self.session.set_desktop(desktop_over(&all));
        self.windows[0].monitor = Some(all[0]);
        self.options.monitors = all;
        self.open_windows(cx);
        self._patience = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(MONITORS_PATIENCE).await;
            _ = this.update(cx, |remote, cx| {
                if remote.spans() && remote.picture.size() != extent(&remote.options.monitors) {
                    log::warn!("the server does not use every monitor, back to one");
                    remote.use_one_monitor(cx);
                }
            });
        }));
    }

    fn use_one_monitor(&mut self, cx: &mut Context<Self>) {
        let mut monitor = self.options.monitors[0];
        let unplugged = !(self.options.all_monitors)()
            .iter()
            .any(|other| (other.left, other.top) == (monitor.left, monitor.top));
        if unplugged {
            // Windows has moved the window.
            monitor = self.current_monitor().unwrap_or(monitor);
        }
        self.windows[0].monitor = Some(monitor);
        self.left = std::mem::replace(&mut self.options.monitors, vec![monitor]);
        self._opening = None;
        self.placed = true;
        let side = |length: u32| u16::try_from(length).unwrap_or(u16::MAX);
        self.session.set_desktop(Desktop::Single {
            width: side(monitor.width),
            height: side(monitor.height),
            scale: monitor.scale,
        });
        self.asked = Some((monitor.width, monitor.height, monitor.scale));
        self.close_others(cx);
        if unplugged {
            let layout = self.layout();
            self.arrange(layout, cx);
        }
        self.tell_arranged(cx);
        cx.notify();
    }

    /// The windows of the other monitors.
    fn close_others(&mut self, cx: &mut Context<Self>) {
        self._patience = None;
        // No longer ours, so that their end is not the end of the session.
        let others = self.windows.split_off(1);
        cx.defer(move |cx| {
            for window in others {
                _ = window.handle.update(cx, |_, window, _| window.remove_window());
            }
        });
    }

    /// A window shows one desktop of its own size: the other monitors are given back, also for the next full screen.
    fn become_window(&mut self, cx: &mut Context<Self>) {
        self.fullscreen = false;
        if self.spans() {
            self.left = self.options.monitors.clone();
            self.options.monitors.truncate(1);
            self.close_others(cx);
            // Whatever was asked for before, the desktop is another one now.
            self.asked = None;
            self.insist = true;
        }
    }

    /// Takes the full screen of the window it replaces, on this monitor, or its lack of it. The caller moves the window.
    pub fn set_fullscreen(&mut self, on: Option<Monitor>, cx: &mut Context<Self>) {
        // Several monitors are its own affair.
        if self.spans() {
            return;
        }
        self.fullscreen = on.is_some();
        if let Some(window) = self.windows.first_mut() {
            window.monitor = on.or(window.monitor);
        }
        if on.is_some() {
            self.options.monitors = on.into_iter().collect();
        }
        cx.notify();
    }

    /// The user drags the connection bar. Far enough down, full screen ends and the mouse holds a window: then returns
    /// `true`.
    pub fn pull_to(&mut self, mouse: (i32, i32), cx: &mut Context<Self>) -> bool {
        if !self.placed || !self.fullscreen {
            return false;
        }
        let all = (self.options.all_monitors)();
        let below = |monitor: &Monitor| mouse.1 - monitor.top > bar::PULL * monitor.scale as i32 / 100;
        if !all.iter().any(|monitor| monitor.contains(mouse) && below(monitor)) {
            return false;
        }
        self.become_window(cx);
        let layout = self.layout();
        cx.spawn(async move |_, _| layout.pull_out(mouse)).detach();
        self.tell_arranged(cx);
        cx.notify();
        true
    }

    /// The user let the connection bar go: on another monitor, the main window goes there. Not before, or each pass over
    /// the edge would change the size and the scale of the desktop.
    pub fn go_to(&mut self, point: (i32, i32), cx: &mut Context<Self>) {
        if !self.placed || !self.fullscreen {
            return;
        }
        let current = self.windows[0].monitor.or_else(|| self.current_monitor());
        if current.is_none_or(|current| current.contains(point)) {
            return;
        }
        if self.spans() {
            // They change places.
            let Some(other) = self.options.monitors.iter().position(|monitor| monitor.contains(point)) else {
                return;
            };
            self.swap_with(other);
        } else {
            let all = (self.options.all_monitors)();
            let Some(target) = all.into_iter().find(|monitor| monitor.contains(point)) else {
                return;
            };
            self.windows[0].monitor = Some(target);
            self.options.monitors = vec![target];
        }
        let layout = self.layout();
        self.arrange(layout, cx);
        cx.notify();
    }

    fn arrange(&self, layout: Layout, cx: &mut Context<Self>) {
        cx.spawn(async move |_, _| layout.apply()).detach();
        self.tell_arranged(cx);
    }

    fn tell_arranged(&self, cx: &mut Context<Self>) {
        // It reads this session.
        let arranged = self.options.arranged.clone();
        cx.defer(move |cx| arranged(cx));
    }

    /// The main window changes places with another one.
    fn swap_with(&mut self, other: usize) {
        self.options.monitors.swap(0, other);
        for index in [0, other] {
            self.windows[index].monitor = Some(self.options.monitors[index]);
        }
    }

    /// One desktop over several monitors.
    pub fn spans(&self) -> bool {
        self.options.monitors.len() > 1
    }

    /// Every event but `Certificate` and `Connected`.
    pub fn handle(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Certificate { .. } | Event::Connected => {}
            Event::Frame | Event::Resized { .. } => {
                self.picture.mark_stale();
                if self.covered {
                    return;
                }
            }
            Event::Pointer(pointer) => return self.set_pointer(pointer, cx),
            Event::Reconnecting { attempt, maximum } => {
                self.reconnecting = Some((attempt, maximum));
                self.round_trip = None;
                self.refresh_cursors(None, cx);
            }
            Event::Reconnected => {
                self.reconnecting = None;
                self.reconnections += 1;
                self.refresh_cursors(None, cx);
            }
            Event::Network { round_trip, bandwidth } => {
                self.round_trip = Some(round_trip);
                self.bandwidth = bandwidth.or(self.bandwidth);
            }
            Event::Ended(failure) => return self.finish(failure, cx),
        }
        cx.notify();
    }

    fn set_pointer(&mut self, pointer: Pointer, cx: &mut Context<Self>) {
        let cursor = match pointer {
            Pointer::Default => Cursor::Default,
            Pointer::Hidden => Cursor::Hidden,
            // Windows takes a picture without any opaque pixel for one without transparency, and shows a black square.
            Pointer::Bitmap { ref bgra, .. } if bgra.iter().skip(3).step_by(4).all(|alpha| *alpha == 0) => {
                Cursor::Hidden
            }
            Pointer::Bitmap {
                width,
                height,
                hotspot,
                bgra,
            } => match CursorImage::new(width, height, hotspot, &bgra) {
                Ok(image) => Cursor::Image(image),
                Err(error) => {
                    log::warn!("cannot show the remote pointer: {error}");
                    Cursor::Default
                }
            },
        };
        let old = self.cursor.replace(cursor);
        self.refresh_cursors(Some(old), cx);
    }

    /// `old` may still be on the screen, so it is freed after the change.
    fn refresh_cursors(&self, old: Option<Cursor>, cx: &mut Context<Self>) {
        let windows: Vec<_> = self.windows.iter().map(|window| window.hwnd).collect();
        cx.spawn(async move |_, _| {
            windows.into_iter().for_each(native::refresh_cursor);
            drop(old);
        })
        .detach();
    }

    pub fn toggle_stats(&mut self, cx: &mut Context<Self>) {
        self.stats_open = !self.stats_open;
        self.measure(cx);
    }

    /// Nothing is measured that nothing shows.
    pub fn measure(&mut self, cx: &mut Context<Self>) {
        let wanted = self.ended.is_some() && (self.stats_open || self.options.pins.any());
        self.stats = match self.stats.take() {
            _ if !wanted => None,
            Some(running) => Some(running),
            None => {
                let history = Rc::new(RefCell::new(History::default()));
                let mut measures = self.session.measure();
                Some(OpenStats {
                    history: history.clone(),
                    _measures: cx.spawn(async move |this, cx| {
                        while let Some(sample) = measures.next().await {
                            history.borrow_mut().push(sample);
                            if this.update(cx, |_, cx| cx.notify()).is_err() {
                                break;
                            }
                        }
                    }),
                })
            }
        };
        cx.notify();
    }

    /// For the panel, while it is open.
    pub fn stats(&self) -> Option<(Rc<RefCell<History>>, Facts)> {
        let stats = self.stats.as_ref().filter(|_| self.stats_open)?;
        let facts = Facts {
            desktop: self.picture.size(),
            round_trip: self.round_trip,
            bandwidth: self.bandwidth,
            lasted: self.started.elapsed(),
            reconnections: self.reconnections,
            udp: self.options.udp,
            pins: self.options.pins,
        };
        Some((stats.history.clone(), facts))
    }

    /// For the charts that stay on the screen.
    pub fn pinned(&self) -> Option<(Rc<RefCell<History>>, Pins)> {
        let stats = self.stats.as_ref()?;
        Some((stats.history.clone(), self.options.pins))
    }

    pub fn set_pins(&mut self, pins: Pins, cx: &mut Context<Self>) {
        self.options.pins = pins;
        (self.options.set_pins.clone())(pins, cx);
        self.measure(cx);
    }

    /// While the mouse moves one. [`Remote::set_pins`] saves it afterwards.
    pub fn move_pins(&mut self, pins: Pins, cx: &mut Context<Self>) {
        self.options.pins = pins;
        cx.notify();
    }

    pub fn is_stats_open(&self) -> bool {
        self.stats_open
    }

    pub fn set_udp(&mut self, on: bool, cx: &mut Context<Self>) {
        self.options.udp = on;
        (self.options.set_udp.clone())(on, cx);
        cx.notify();
    }

    pub fn toggle_fullscreen(&mut self, cx: &mut Context<Self>) {
        if !self.placed {
            return;
        }
        if let Some(part) = &self.part {
            // It reads this session.
            let toggle = part.toggle.clone();
            return cx.defer(move |cx| toggle(cx));
        }
        self.several_monitors = (self.options.all_monitors)().len() > 1;
        if self.fullscreen {
            self.become_window(cx);
        } else {
            self.fullscreen = true;
            // The window may have been moved to another monitor meanwhile.
            let monitor = self.current_monitor().or(self.windows[0].monitor);
            self.windows[0].monitor = monitor;
            self.options.monitors = monitor.into_iter().collect();
        }
        let layout = self.layout();
        self.arrange(layout, cx);
        cx.notify();
    }

    /// The main window has this size, in physical pixels, and this scale, in percent: asks the server to follow.
    pub fn follow_window(&mut self, client: (u32, u32), scale: u32) {
        // The desktop over several monitors has the size of all of them.
        if !self.placed || self.spans() {
            return;
        }
        let asked = Some((client.0, client.1, scale));
        if self.asked != asked {
            self.asked = asked;
            let side = |length: u32| u16::try_from(length).unwrap_or(u16::MAX);
            let (width, height) = (side(client.0), side(client.1));
            if std::mem::take(&mut self.insist) {
                self.session.set_desktop(Desktop::Single { width, height, scale });
            } else {
                self.session.resize(width, height, scale);
            }
        }
    }

    /// The protocol only knows even widths.
    fn fills(&self, client: (u32, u32)) -> bool {
        let (width, height) = self.picture.size();
        width.abs_diff(client.0) <= 1 && height == client.1
    }

    /// Where the desktop is in one of the windows.
    pub fn placement(&self, window: usize, client: (u32, u32)) -> Placement {
        let desktop = self.picture.size();
        if self.spans() {
            Placement::on_monitor(desktop, &self.options.monitors, window)
        } else if self.left.len() > 1 && extent(&self.left) == desktop {
            Placement::of_first(&self.left, client)
        } else if self.fills(client) {
            Placement::unscaled(desktop, (0, 0))
        } else {
            // Also until the server follows: the whole desktop stays in view.
            Placement::fitted(desktop, client)
        }
    }

    /// Disconnects, closes every window, then tells the owner. Only the first call counts.
    pub fn finish(&mut self, failure: Option<Failure>, cx: &mut Context<Self>) {
        let Some(ended) = self.ended.take() else { return };
        // No window from here on.
        self.placed = false;
        self._opening = None;
        self._patience = None;
        self.stats = None;
        self.session.disconnect();
        let windows = std::mem::take(&mut self.windows);
        self.main_hwnd.set(0);
        // One of them may be in the middle of an update.
        cx.defer(move |cx| {
            for window in windows {
                // Fails for a window that is gone already.
                _ = window.handle.update(cx, |_, window, _| window.remove_window());
            }
            ended(failure, cx);
        });
    }
}

fn window_options(title: SharedString) -> WindowOptions {
    WindowOptions {
        titlebar: Some(TitlebarOptions {
            title: Some(title),
            ..Default::default()
        }),
        // Shown by `Layout`, once in place.
        show: false,
        focus: false,
        // The smallest desktop there is.
        window_min_size: Some(size(px(200.), px(200.))),
        // With several monitors only one window is active, and the picture moves in all of them.
        inactive_frame_interval: None,
        ..Default::default()
    }
}

/// Moves the windows. For a task: GPUI must not be updating meanwhile.
struct Layout {
    windows: Vec<(isize, Option<Monitor>)>,
    fullscreen: bool,
}

impl Layout {
    fn dress(&self) {
        let Some((&(main, _), others)) = self.windows.split_first() else {
            return;
        };
        for (hwnd, _) in &self.windows {
            win::window::set_app_icon(*hwnd);
        }
        for (hwnd, _) in others {
            native::set_owner(*hwnd, main);
        }
    }

    fn show(&self, size: (u32, u32)) {
        let Some(&(main, monitor)) = self.windows.first() else {
            return;
        };
        native::place(main, size, monitor.map(|monitor| (monitor.left, monitor.top)));
        if self.fullscreen {
            self.apply();
        }
        native::activate(main);
    }

    fn pull_out(&self, mouse: (i32, i32)) {
        if let Some(&(main, _)) = self.windows.first() {
            win::window::pull_out(main, mouse);
        }
    }

    fn apply(&self) {
        for (index, &(hwnd, monitor)) in self.windows.iter().enumerate() {
            if self.fullscreen {
                let monitor = monitor.or_else(|| monitors::of_window(hwnd));
                if let Some(Monitor {
                    left,
                    top,
                    width,
                    height,
                    ..
                }) = monitor
                {
                    win::window::enter_fullscreen(hwnd, (left, top, width, height));
                }
            } else if index == 0 {
                win::window::leave_fullscreen(hwnd);
                if let Some(monitor) = monitor {
                    // The bar may have taken it to another one than it came from.
                    native::bring_to(hwnd, (monitor.left, monitor.top));
                }
            }
            if index > 0 {
                native::set_visible(hwnd, self.fullscreen);
            }
        }
    }
}
