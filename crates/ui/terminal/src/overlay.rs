//! Over the text: the connection bar of full screen, as a remote desktop has it, and the stats.

use std::time::{Duration, Instant};

use gpui_kit::*;
use ui_kit::bar;
use win::monitors::{self, Monitor};

use crate::{
    Link,
    stats::{self, Facts},
    view::View,
};

/// Between two measures: for the charts, and for the signal in the bar.
const CLOSE_LOOK: Duration = Duration::from_secs(1);
const GLANCE: Duration = Duration::from_secs(5);

impl View {
    /// What a pinned bar takes from the text: it must not hide the first line.
    pub fn top(&self) -> f32 {
        if self.fullscreen && self.bar.is_pinned() {
            bar::HEIGHT
        } else {
            0.
        }
    }

    /// Measures as often as somebody looks, and not at all otherwise.
    pub fn follow_pace(&mut self, cx: &mut Context<Self>) {
        let wanted = match (&self.link, self.covered) {
            (Link::Connected, false) if self.stats_open => Some(CLOSE_LOOK),
            (Link::Connected, false) if self.fullscreen => Some(GLANCE),
            _ => None,
        };
        if std::mem::replace(&mut self.pace, wanted) != wanted {
            // The charts have one value a second.
            self.history = stats::History::default();
            let measure = self.options.measure.clone();
            cx.defer(move |cx| measure(wanted, cx));
        }
    }

    pub fn toggle_stats(&mut self, cx: &mut Context<Self>) {
        self.stats_open = !self.stats_open;
        self.follow_pace(cx);
        cx.notify();
    }

    pub fn stats(&self, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let close = Box::new(cx.listener(|view, _: &ClickEvent, window, cx| {
            view.focus.focus(window, cx);
            view.toggle_stats(cx);
        }));
        let facts = Facts {
            size: self.terminal.size(),
            lasted: self.since.elapsed(),
            reconnections: self.reconnections,
        };
        let top = if self.fullscreen { bar::HEIGHT } else { 0. };
        self.stats_open.then(|| stats::draw(&self.history, &facts, top, close))
    }

    pub fn connection_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        if !self.fullscreen {
            return None;
        }
        let now = Instant::now();
        self.bar.update(now);
        if self.bar.is_sliding() {
            window.request_animation_frame();
        }
        type Do = fn(&mut View, &mut Context<View>);
        let click = |action: Do| {
            Box::new(cx.listener(move |view, _: &ClickEvent, window: &mut Window, cx| {
                view.focus.focus(window, cx);
                action(view, cx);
            }))
        };
        let actions = bar::Actions {
            pin: click(|view, cx| {
                view.bar.toggle_pin();
                cx.notify();
            }),
            stats: click(Self::toggle_stats),
            files: Some(Box::new(
                cx.listener(|view, _: &ClickEvent, window, cx| view.toggle_files(window, cx)),
            )),
            grab: Box::new(cx.listener(|view, event: &MouseDownEvent, window, cx| {
                // As on a title bar.
                if event.click_count == 2 {
                    return view.toggle_fullscreen(cx);
                }
                view.bar
                    .grab(event.position.x.as_f32(), window.viewport_size().width.as_f32());
            })),
            all_monitors: None,
            minimize: click(|view, cx| view.minimize(cx)),
            restore: click(Self::toggle_fullscreen),
            close: click(Self::close),
        };
        let look = bar::Look {
            title: self.shown_title().into(),
            face: self.options.face.clone(),
            round_trip: self.round_trip.map(|time| time.round() as u32),
            stats_keys: "Ctrl+Shift+S",
            pinned: self.bar.is_pinned(),
            position: self.bar.position(now),
            left: self.bar.left(window.viewport_size().width.as_f32()),
            on_all_monitors: false,
        };
        (look.position > 0.).then(|| bar::draw(look, actions, window))
    }

    /// Returns whether the bar took the move.
    pub fn bar_moved(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) -> bool {
        if !self.fullscreen {
            self.bar.release();
            return false;
        }
        let (x, y) = (event.position.x.as_f32(), event.position.y.as_f32());
        let width = window.viewport_size().width.as_f32();
        if self.bar.is_grabbed() {
            if event.pressed_button == Some(MouseButton::Left) {
                self.bar.drag(x, width);
                self.pull(event.position, window, cx);
                cx.notify();
                return true;
            }
            // The release went to another program.
            self.bar.release();
        }
        // The user selects text, or the program there holds the mouse.
        if event.pressed_button.is_some() {
            return false;
        }
        let now = Instant::now();
        if self.bar.mouse_move(x, y, width, now) {
            self.bar_leaves = self.bar.leaves_in(now).map(|delay| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(delay).await;
                    _ = this.update(cx, |_, cx| cx.notify());
                })
            });
            cx.notify();
        }
        false
    }

    /// Far enough down, full screen ends and the mouse holds a window.
    fn pull(&mut self, position: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        let Some((mouse, Some(monitor))) = self.on_screen(position, window) else {
            return;
        };
        if mouse.1 - monitor.top <= bar::PULL * monitor.scale as i32 / 100 {
            return;
        }
        self.bar.release();
        let hwnd = self.hwnd();
        self.set_fullscreen(false, cx);
        cx.spawn(async move |_, _| win::window::pull_out(hwnd, mouse)).detach();
        self.tell_arranged(cx);
    }

    /// The user let the bar go: on another monitor, the window goes there.
    pub fn bar_released(&mut self, position: Point<Pixels>, window: &Window, cx: &mut Context<Self>) {
        if !self.bar.is_grabbed() {
            return;
        }
        self.bar.release();
        let Some((_, Some(target))) = self.on_screen(position, window) else {
            return;
        };
        let hwnd = self.hwnd();
        let place = |monitor: Monitor| (monitor.left, monitor.top, monitor.width, monitor.height);
        if monitors::of_window(hwnd).map(place) != Some(place(target)) {
            cx.spawn(async move |_, _| win::window::enter_fullscreen(hwnd, place(target)))
                .detach();
            self.tell_arranged(cx);
        }
    }

    /// The mouse on the screens of this computer, and the one it is on. The window fills a monitor.
    fn on_screen(&self, position: Point<Pixels>, window: &Window) -> Option<((i32, i32), Option<Monitor>)> {
        let filled = monitors::of_window(self.hwnd())?;
        let physical = |length: Pixels| (length.as_f32() * window.scale_factor()).round() as i32;
        let mouse = (filled.left + physical(position.x), filled.top + physical(position.y));
        let on = monitors::all().into_iter().find(|monitor| monitor.contains(mouse));
        Some((mouse, on))
    }
}
