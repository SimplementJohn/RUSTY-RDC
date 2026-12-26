//! What shows while a session is dragged: where it would land, and the bin. A window above the sessions, for one that is
//! drawn by them would be under the others.

use gpui_kit::{prelude::FluentBuilder, *};
use ui_kit::{theme, tile::Face};
use win::{monitors::Monitor, overlay};

use crate::{Area, part_of};

/// The bin, in logical pixels: its size, and how far its middle is from the bottom.
const BIN: f32 = 56.;
const RISE: f32 = 64.;
/// The mouse may miss it a little.
const NEAR: f32 = 44.;

/// What the mouse holds.
#[derive(Clone)]
pub struct Dragged {
    pub face: Face,
    /// Over the sessions, in physical pixels.
    pub over: Monitor,
    /// Where it would land, in parts of `over`.
    pub zone: Option<Area>,
    /// Whether it can leave: only one that is there shows the bin.
    pub bin: bool,
}

pub struct Target {
    hwnd: isize,
    ready: bool,
    dragged: Option<Dragged>,
    placed: Option<Monitor>,
}

/// The mouse is on the bin of this area.
pub fn is_on_bin(over: Monitor) -> bool {
    let Some((x, y)) = part_of(over) else { return false };
    let scale = over.scale as f32 / 100.;
    let (x, y) = (
        (x - 0.5) * over.width as f32,
        (y - 1.) * over.height as f32 + RISE * scale,
    );
    x.hypot(y) <= NEAR * scale
}

impl Target {
    /// Opens the window, hidden until something is dragged.
    pub fn open(cx: &mut App) -> Entity<Self> {
        let target = cx.new(|_| Self {
            hwnd: 0,
            ready: false,
            dragged: None,
            placed: None,
        });
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(400.), px(300.)), cx)),
            titlebar: None,
            kind: WindowKind::PopUp,
            window_background: WindowBackgroundAppearance::Transparent,
            show: false,
            focus: false,
            is_movable: false,
            is_resizable: false,
            inactive_frame_interval: None,
            ..Default::default()
        };
        let view = target.clone();
        let opened = cx.open_window(options, move |window, cx| {
            let hwnd = win::window::hwnd(window);
            view.update(cx, |target, _| target.hwnd = hwnd);
            view
        });
        let there = target.clone();
        cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                return log::error!("the target of the split screen does not open: {error:#}");
            }
            let hwnd = there.update(cx, |target, _| target.hwnd);
            overlay::prepare(hwnd);
            there.update(cx, |target, cx| {
                target.ready = true;
                target.follow(cx);
            });
        })
        .detach();
        target
    }

    /// `None`: nothing is dragged any more, or not over the sessions.
    pub fn show(&mut self, dragged: Option<Dragged>, cx: &mut Context<Self>) {
        self.dragged = dragged;
        self.follow(cx);
        cx.notify();
    }

    fn follow(&mut self, cx: &mut Context<Self>) {
        let over = self.dragged.as_ref().map(|dragged| dragged.over);
        if !self.ready || self.placed == over {
            return;
        }
        self.placed = over;
        let hwnd = self.hwnd;
        cx.spawn(async move |_, _| match over {
            Some(over) => {
                overlay::place(hwnd, (over.left, over.top, over.width as i32, over.height as i32));
                overlay::set_visible(hwnd, true);
                overlay::raise(hwnd);
            }
            None => overlay::set_visible(hwnd, false),
        })
        .detach();
    }
}

impl Render for Target {
    fn render(&mut self, window: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let root = div().relative().size_full();
        let Some(dragged) = &self.dragged else { return root };
        let view = window.viewport_size();
        let hot = dragged.bin && is_on_bin(dragged.over);
        let zone = dragged.zone.filter(|_| !hot).map(|zone| {
            div()
                .absolute()
                .left(view.width * zone.left + px(4.))
                .top(view.height * zone.top + px(4.))
                .w(view.width * zone.width - px(8.))
                .h(view.height * zone.height - px(8.))
                .rounded(px(10.))
                .border_2()
                .border_color(theme::dock_accent())
                .bg(theme::drop_zone())
        });
        let side = if hot { BIN + 16. } else { BIN };
        let bin = div()
            .absolute()
            .left(view.width / 2. - px(side / 2.))
            .top(view.height - px(RISE + side / 2.))
            .size(px(side))
            .rounded_full()
            .flex()
            .items_center()
            .justify_center()
            .border_1()
            .border_color(theme::dock_border())
            .bg(if hot { theme::close_hover() } else { theme::dock() })
            .text_color(theme::on_dock())
            .font_family(ui_kit::fonts::SYMBOLS)
            .text_size(px(20.))
            .child("\u{e74d}");
        let held = part_of(dragged.over).map(|(x, y)| {
            div()
                .absolute()
                .left(view.width * x + px(10.))
                .top(view.height * y + px(10.))
                .child(dragged.face.tile(32., window))
        });
        root.children(zone)
            .when(dragged.bin, |root| root.child(bin))
            .children(held)
    }
}
