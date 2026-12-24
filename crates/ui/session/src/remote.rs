//! What the windows of a session share, and their life from the first to the last.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::PoisonError,
    time::{Duration, Instant},
};

use engine::{Event, Failure, FailureKind, Pointer, Session};
use gpui_kit::*;
use tokio::sync::mpsc;
use win::monitors::{self, Monitor};

use crate::{
    Ended, Options,
    input::Toggle,
    native::{self, Cursor, CursorImage},
    picture::Picture,
    placement::Placement,
    stats::{Facts, History},
    view::SessionView,
};

/// A server that did not take the asked size by then will not: the picture is scaled instead.
const RESIZE_PATIENCE: Duration = Duration::from_secs(3);

/// When the desktop's size is not known yet.
const DEFAULT_SIZE: (u32, u32) = (1024, 768);

pub struct Remote {
    pub session: Rc<Session>,
    pub options: Options,
    pub picture: Picture,
    pub cursor: Rc<RefCell<Cursor>>,
    pub toggle: mpsc::UnboundedSender<Toggle>,
    pub fullscreen: bool,
    /// Attempt and maximum, while the connection is lost.
    pub reconnecting: Option<(u32, u32)>,
    pub round_trip: Option<u32>,
    bandwidth: Option<u32>,
    reconnections: u32,
    started: Instant,
    /// While the panel is open.
    stats: Option<OpenStats>,
    /// The first is the main one. The others exist with several monitors only.
    windows: Vec<OpenWindow>,
    main_hwnd: Rc<Cell<isize>>,
    /// Physical size and scale last asked for.
    asked: Option<(u32, u32, u32)>,
    /// The server did not follow the window.
    fixed_size: bool,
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
            options,
            picture,
            cursor: Rc::default(),
            toggle,
            reconnecting: None,
            round_trip: None,
            bandwidth: None,
            reconnections: 0,
            started: Instant::now(),
            stats: None,
            windows: Vec::new(),
            main_hwnd,
            asked: None,
            fixed_size: false,
            placed: false,
            ended: Some(ended),
            _opening: None,
            _patience: None,
            _toggles: cx.spawn(async move |this, cx| {
                while let Some(toggle) = toggles.recv().await {
                    let ran = this.update(cx, |remote, cx| match toggle {
                        Toggle::Fullscreen => remote.toggle_fullscreen(cx),
                        Toggle::Stats => remote.toggle_stats(cx),
                    });
                    if ran.is_err() {
                        break;
                    }
                }
            }),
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

    pub fn open_windows(&mut self, cx: &mut Context<Self>) {
        let monitors: Vec<_> = if self.options.monitors.is_empty() {
            vec![None]
        } else {
            self.options.monitors.iter().copied().map(Some).collect()
        };
        let remote = cx.entity();
        self._opening = Some(cx.spawn(async move |_, cx| {
            for (index, monitor) in monitors.into_iter().enumerate() {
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
            let (layout, size) = cx.update(|cx| {
                let remote = remote.read(cx);
                (remote.layout(), remote.first_window_size())
            });
            layout.show(size);
            cx.update(|cx| {
                remote.update(cx, |remote, cx| {
                    remote.placed = true;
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

    /// One desktop over several monitors.
    pub fn spans(&self) -> bool {
        self.options.monitors.len() > 1
    }

    /// Every event but `Certificate` and `Connected`.
    pub fn handle(&mut self, event: Event, cx: &mut Context<Self>) {
        match event {
            Event::Certificate { .. } | Event::Connected => {}
            Event::Frame | Event::Resized { .. } => self.picture.mark_stale(),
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
        self.stats = match self.stats.take() {
            Some(_) => None,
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

    pub fn stats(&self) -> Option<(Rc<RefCell<History>>, Facts)> {
        let stats = self.stats.as_ref()?;
        let facts = Facts {
            desktop: self.picture.size(),
            round_trip: self.round_trip,
            bandwidth: self.bandwidth,
            lasted: self.started.elapsed(),
            reconnections: self.reconnections,
            udp: self.options.udp,
        };
        Some((stats.history.clone(), facts))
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
        self.fullscreen = !self.fullscreen;
        let layout = self.layout();
        cx.spawn(async move |_, _| layout.apply()).detach();
        cx.notify();
    }

    /// The main window has this size, in physical pixels, and this scale, in percent: asks the server to follow.
    pub fn follow_window(&mut self, client: (u32, u32), scale: u32, cx: &mut Context<Self>) {
        // Over several monitors the desktop keeps its size, or going back to full screen would lose the monitors.
        if !self.placed || self.spans() {
            return;
        }
        let asked = Some((client.0, client.1, scale));
        if self.asked != asked {
            self.asked = asked;
            let side = |length: u32| u16::try_from(length).unwrap_or(u16::MAX);
            self.session.resize(side(client.0), side(client.1), scale);
            self._patience = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(RESIZE_PATIENCE).await;
                _ = this.update(cx, |remote, cx| {
                    remote.fixed_size = !remote.fills(client);
                    cx.notify();
                });
            }));
        }
        if self.fills(client) {
            self.fixed_size = false;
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
        if self.spans() && self.fullscreen {
            Placement::on_monitor(desktop, &self.options.monitors, window)
        } else if self.spans() || self.fixed_size {
            Placement::fitted(desktop, client)
        } else {
            Placement::unscaled(desktop, (0, 0))
        }
    }

    /// Disconnects, closes every window, then tells the owner. Only the first call counts.
    pub fn finish(&mut self, failure: Option<Failure>, cx: &mut Context<Self>) {
        let Some(ended) = self.ended.take() else { return };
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
    fn show(&self, size: (u32, u32)) {
        let Some((&(main, monitor), others)) = self.windows.split_first() else {
            return;
        };
        for (hwnd, _) in &self.windows {
            win::window::set_app_icon(*hwnd);
        }
        for (hwnd, _) in others {
            native::set_owner(*hwnd, main);
        }
        native::place(main, size, monitor.map(|monitor| (monitor.left, monitor.top)));
        if self.fullscreen {
            self.apply();
        }
        native::activate(main);
    }

    fn apply(&self) {
        for (index, &(hwnd, monitor)) in self.windows.iter().enumerate() {
            if self.fullscreen {
                // A single window may have been moved to another monitor meanwhile.
                let monitor = match monitor {
                    Some(monitor) if self.windows.len() > 1 => Some(monitor),
                    _ => monitors::of_window(hwnd),
                };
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
            }
            if index > 0 {
                native::set_visible(hwnd, self.fullscreen);
            }
        }
    }
}
