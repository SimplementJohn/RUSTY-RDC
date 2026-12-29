//! Several sessions side by side in one window: the host. It draws what is around them, their names and what is between
//! them. The sessions keep windows of their own, which `win::group` holds in their places.

mod layout;
mod target;

use std::{cell::RefCell, rc::Rc, time::Duration};

use gpui_kit::{prelude::FluentBuilder, *};
use ui_kit::{fonts, i18n::tr, theme, tile::Face, widgets::hint_view};
use win::{group, monitors, monitors::Monitor, overlay};

pub use layout::{Area, Divider, Layout, MOST, Zone};
pub use target::{Dragged, Target, is_on_bin};

/// Windows still holds a window that was dropped on the top of the screen for a moment.
const SETTLES: Duration = Duration::from_millis(50);
/// The light goes to another session in this time.
const GLOW: Duration = Duration::from_millis(180);
/// A press that moves further is a drag.
const DRAG: f32 = 4.;
/// Of the window, in full screen: it has no title bar there.
const BUTTON: f32 = 44.;

/// A session of the split screen.
#[derive(Clone)]
pub struct Item {
    pub id: u64,
    pub hwnd: isize,
    pub name: SharedString,
    pub face: Face,
}

pub enum SplitEvent {
    /// The keyboard goes to this one.
    Activate(u64),
    /// Back to the dock.
    Remove(u64),
    /// It is dragged: `win::overlay::mouse` tells where.
    Carry(u64),
    Drop(u64),
    /// To full screen or back.
    Arranged,
    /// The user wants to close the window.
    Close,
}

enum Held {
    Divider(Divider),
    Header { id: u64, at: Point<Pixels>, moved: bool },
}

/// What the messages of the window read, outside of GPUI.
struct Shared {
    layout: Layout,
    windows: Vec<(u64, isize)>,
}

pub struct Split {
    hwnd: isize,
    window: Option<AnyWindowHandle>,
    shared: Rc<RefCell<Shared>>,
    items: Vec<Item>,
    active: Option<u64>,
    fullscreen: bool,
    maximized: bool,
    held: Option<Held>,
}

impl EventEmitter<SplitEvent> for Split {}

impl Split {
    /// Opens the window, hidden. The task ends with its number, `None` when it does not open.
    pub fn open(layout: Layout, items: Vec<Item>, cx: &mut App) -> (Entity<Self>, Task<Option<isize>>) {
        let title = title(&items);
        let split = cx.new(|_| Self::new(layout, items));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::centered(None, size(px(1000.), px(690.)), cx)),
            show: false,
            focus: false,
            titlebar: Some(TitlebarOptions {
                title: Some(title),
                ..Default::default()
            }),
            window_min_size: Some(size(px(640.), px(400.))),
            // One of its sessions is the active window, never this one: it must follow the mouse as smoothly.
            inactive_frame_interval: None,
            ..Default::default()
        };
        let view = split.clone();
        let opened = cx.open_window(options, move |window, cx| {
            view.update(cx, |split, cx| split.opened(window, cx));
            view
        });
        let there = split.clone();
        let task = cx.spawn(async move |cx| {
            if let Err(error) = opened.await {
                log::error!("the split screen does not open: {error:#}");
                return None;
            }
            let hwnd = there.update(cx, |split, _| split.hwnd);
            win::window::set_app_icon(hwnd);
            Some(hwnd)
        });
        (split, task)
    }

    fn new(layout: Layout, items: Vec<Item>) -> Self {
        let windows = windows(&items);
        Self {
            hwnd: 0,
            window: None,
            shared: Rc::new(RefCell::new(Shared { layout, windows })),
            items,
            active: None,
            fullscreen: false,
            maximized: false,
            held: None,
        }
    }

    fn opened(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        theme::follow_windows(window, cx);
        self.hwnd = win::window::hwnd(window);
        self.window = Some(window.window_handle());
        cx.observe_window_bounds(window, |split, window, cx| split.sized(window.is_maximized(), cx))
            .detach();
        let this = cx.weak_entity();
        // The application asks first, and closes the sessions itself.
        window.on_window_should_close(cx, move |_, cx| {
            _ = this.update(cx, |_, cx| cx.emit(SplitEvent::Close));
            false
        });
    }

    /// Its window, 0 until it is there.
    pub fn hwnd(&self) -> isize {
        self.hwnd
    }

    pub fn layout(&self) -> Layout {
        self.shared.borrow().layout.clone()
    }

    pub fn contains(&self, id: u64) -> bool {
        self.shared.borrow().layout.contains(id)
    }

    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen
    }

    /// The user moves a session.
    pub fn is_dragged(&self) -> bool {
        self.held.is_some()
    }

    /// The caller lets the windows join and leave, then shows them: see [`win::group`].
    pub fn set(&mut self, layout: Layout, items: Vec<Item>, cx: &mut Context<Self>) {
        *self.shared.borrow_mut() = Shared {
            layout,
            windows: windows(&items),
        };
        self.items = items;
        let title = title(&self.items);
        if let Some(window) = self.window {
            cx.defer(move |cx| _ = window.update(cx, |_, window, _| window.set_window_title(&title)));
        }
        cx.notify();
    }

    pub fn set_active(&mut self, id: Option<u64>, cx: &mut Context<Self>) {
        if self.active != id {
            self.active = id;
            cx.notify();
        }
    }

    /// The places of the windows, for [`win::group::set`].
    pub fn arrange(&self) -> group::Arrange {
        let (shared, hwnd) = (self.shared.clone(), self.hwnd);
        Rc::new(move |(width, height)| {
            let scale = monitors::of_window(hwnd).map_or(1., |monitor| monitor.scale as f32 / 100.);
            let shared = shared.borrow();
            let places = shared.layout.places((width as f32, height as f32), scale);
            let window = |id| shared.windows.iter().find(|(known, _)| *known == id);
            places
                .into_iter()
                .filter_map(|place| {
                    let body = place.body;
                    let area = (body.left as i32, body.top as i32, body.width as i32, body.height as i32);
                    Some((window(place.id)?.1, area))
                })
                .collect()
        })
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.hwnd = 0;
        if let Some(window) = self.window.take() {
            cx.defer(move |cx| _ = window.update(cx, |_, window, _| window.remove_window()));
        }
    }

    /// Takes the full screen of the window it replaces, or its lack of it. The caller moves the window.
    pub fn set_fullscreen(&mut self, on: bool, cx: &mut Context<Self>) {
        self.fullscreen = on;
        cx.notify();
    }

    pub fn toggle_fullscreen(&mut self, cx: &mut Context<Self>) {
        let hwnd = self.hwnd;
        let Some(monitor) = monitors::of_window(hwnd) else {
            return;
        };
        self.fullscreen = !self.fullscreen;
        let bounds = self.fullscreen.then_some(monitor).map(place);
        cx.spawn(async move |_, _| match bounds {
            Some(bounds) => win::window::enter_fullscreen(hwnd, bounds),
            None => win::window::leave_fullscreen(hwnd),
        })
        .detach();
        cx.emit(SplitEvent::Arranged);
        cx.notify();
    }

    /// Maximized, it goes to full screen, as a single session does.
    fn sized(&mut self, maximized: bool, cx: &mut Context<Self>) {
        let was = std::mem::replace(&mut self.maximized, maximized);
        if was || !maximized || self.fullscreen {
            return;
        }
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SETTLES).await;
            _ = this.update(cx, |split, cx| {
                if split.maximized && !split.fullscreen {
                    split.toggle_fullscreen(cx);
                }
            });
        })
        .detach();
    }

    // The mouse.

    fn move_divider(&mut self, divider: Divider, to: Option<(f32, f32)>, cx: &mut Context<Self>) {
        self.shared.borrow_mut().layout.move_divider(divider, to);
        let hwnd = self.hwnd;
        cx.spawn(async move |_, _| group::show(hwnd)).detach();
        cx.notify();
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, window: &Window, cx: &mut Context<Self>) {
        if self.held.is_none() {
            return;
        }
        if event.pressed_button != Some(MouseButton::Left) {
            // The release went to another program.
            return self.released(cx);
        }
        match &mut self.held {
            Some(Held::Divider(divider)) => {
                let (divider, view) = (*divider, window.viewport_size());
                let to = (event.position.x / view.width, event.position.y / view.height);
                self.move_divider(divider, Some(to), cx);
            }
            Some(Held::Header { id, at, moved }) => {
                let away = event.position - *at;
                *moved |= away.x.as_f32().abs().max(away.y.as_f32().abs()) > DRAG;
                if *moved {
                    cx.emit(SplitEvent::Carry(*id));
                }
            }
            None => {}
        }
    }

    fn released(&mut self, cx: &mut Context<Self>) {
        match self.held.take() {
            Some(Held::Header { id, moved: true, .. }) => cx.emit(SplitEvent::Drop(id)),
            Some(Held::Header { id, .. }) => cx.emit(SplitEvent::Activate(id)),
            Some(Held::Divider(_)) | None => {}
        }
        cx.notify();
    }

    // The drawing. The layout counts in physical pixels, as the windows do.

    fn header(
        &self,
        place: &layout::Placed,
        last: bool,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let id = place.id;
        let item = self.items.iter().find(|item| item.id == id)?;
        let active = self.active == Some(id);
        let remove = div()
            .id(("remove", id as usize))
            .flex_none()
            .w(px(layout::HEADER))
            .h_full()
            .flex()
            .items_center()
            .justify_center()
            .font_family(fonts::SYMBOLS)
            .text_size(px(12.))
            .hover(|style| style.bg(theme::dock_border()))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(move |_, _, _, cx| cx.emit(SplitEvent::Remove(id))))
            .tooltip(|_, cx| hint_view(tr("Retirer de l’écran partagé", "Remove from the split screen"), cx))
            .child("\u{e74d}");
        Some(
            at(place.header, window.scale_factor())
                .flex()
                .items_center()
                .gap(px(8.))
                .pl(px(8.))
                .when(last, |header| header.pr(px(3. * BUTTON)))
                .bg(theme::dock())
                .rounded_t(px(6.))
                .when(!active, |header| header.hover(|style| style.bg(theme::dock_hover())))
                .text_color(if active {
                    theme::on_dock()
                } else {
                    theme::faint_on_dock()
                })
                .text_size(px(12.))
                .cursor(CursorStyle::OpenHand)
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |split, event: &MouseDownEvent, _, _| {
                        split.held = Some(Held::Header {
                            id,
                            at: event.position,
                            moved: false,
                        });
                    }),
                )
                .child(div().flex_none().child(item.face.tile(18., window)))
                .child(div().flex_1().min_w_0().truncate().child(item.name.clone()))
                .child(remove)
                .map(|header| {
                    if active {
                        let glow = ElementId::from(("title", id as usize));
                        let header = header.with_animation(glow, light(), |header, part| header.bg(front(part)));
                        header.into_any_element()
                    } else {
                        header.into_any_element()
                    }
                }),
        )
    }

    /// The hole for a window, with its frame.
    fn frame(&self, place: &layout::Placed, window: &Window) -> impl IntoElement + use<> {
        let frame = at(place.whole, window.scale_factor())
            .border(px(layout::FRAME))
            .rounded_t(px(6.))
            .border_color(theme::dock());
        if self.active != Some(place.id) {
            return frame.into_any_element();
        }
        let glow = ElementId::from(("frame", place.id as usize));
        let frame = frame.with_animation(glow, light(), |frame, part| frame.border_color(front(part)));
        frame.into_any_element()
    }

    fn divider(&self, divider: Divider, line: Area, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let view = window.viewport_size();
        let along = matches!(divider, Divider::Columns);
        let bar = div().absolute().map(|bar| {
            if along {
                bar.left(view.width * line.left - px(layout::GAP / 2.))
                    .top_0()
                    .w(px(layout::GAP))
                    .h_full()
                    .cursor(CursorStyle::ResizeLeftRight)
            } else {
                bar.left(view.width * line.left)
                    .top(view.height * line.top - px(layout::GAP / 2.))
                    .w(view.width * line.width)
                    .h(px(layout::GAP))
                    .cursor(CursorStyle::ResizeUpDown)
            }
        });
        let held = matches!(self.held, Some(Held::Divider(held)) if held == divider);
        bar.id(("divider", usize::from(!along) + (line.left * 1000.) as usize))
            .hover(|style| style.bg(theme::dock_accent()))
            .when(held, |bar| bar.bg(theme::dock_accent()))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |split, event: &MouseDownEvent, _, cx| {
                    if event.click_count == 2 {
                        split.held = None;
                        split.move_divider(divider, None, cx);
                    } else {
                        split.held = Some(Held::Divider(divider));
                        cx.notify();
                    }
                }),
            )
    }

    fn buttons(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        type Do = fn(&mut Split, &mut Window, &mut Context<Split>);
        let button = |id: &'static str, glyph: &'static str, danger: bool, action: Do| {
            div()
                .id(id)
                .w(px(BUTTON))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .hover(move |style| {
                    style.bg(if danger {
                        theme::close_hover()
                    } else {
                        theme::dock_hover()
                    })
                })
                .on_click(cx.listener(move |split, _, window, cx| action(split, window, cx)))
                .child(glyph)
        };
        div()
            .absolute()
            .top_0()
            .right_0()
            .h(px(layout::HEADER))
            .flex()
            .font_family(fonts::SYMBOLS)
            .text_size(px(10.))
            .child(button("minimize", "\u{e921}", false, |_, window, _| {
                window.minimize_window()
            }))
            .child(button("restore", "\u{e923}", false, |split, _, cx| {
                split.toggle_fullscreen(cx)
            }))
            .child(button("close", "\u{e8bb}", true, |_, _, cx| cx.emit(SplitEvent::Close)))
    }
}

fn light() -> Animation {
    let time = if win::window::has_animations() {
        GLOW
    } else {
        Duration::from_millis(1)
    };
    Animation::new(time).with_easing(ease_out_quint())
}

/// From the colour around the sessions to the one of the session in front.
fn front(part: f32) -> Rgba {
    let (from, to) = (theme::dock(), theme::dock_front());
    let mix = |from: f32, to: f32| from + (to - from) * part;
    Rgba {
        r: mix(from.r, to.r),
        g: mix(from.g, to.g),
        b: mix(from.b, to.b),
        a: mix(from.a, to.a),
    }
}

fn place(monitor: Monitor) -> (i32, i32, u32, u32) {
    (monitor.left, monitor.top, monitor.width, monitor.height)
}

fn windows(items: &[Item]) -> Vec<(u64, isize)> {
    items.iter().map(|item| (item.id, item.hwnd)).collect()
}

fn title(items: &[Item]) -> SharedString {
    let names: Vec<_> = items.iter().map(|item| item.name.to_string()).collect();
    format!("{} - {}", names.join(" + "), tr("Écran partagé", "Split screen")).into()
}

fn at(area: Area, scale: f32) -> Div {
    div()
        .absolute()
        .left(px(area.left / scale))
        .top(px(area.top / scale))
        .w(px(area.width / scale))
        .h(px(area.height / scale))
}

/// The mouse everywhere, as long as a button that went down here is held.
fn follow_mouse(cx: &mut Context<Split>) -> impl IntoElement + use<> {
    let (moved, released) = (cx.weak_entity(), cx.weak_entity());
    canvas(
        |_, _, _| (),
        move |_, (), window, _| {
            window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                if phase == DispatchPhase::Bubble {
                    _ = moved.update(cx, |split, cx| split.mouse_moved(event, window, cx));
                }
            });
            window.on_mouse_event(move |event: &MouseUpEvent, phase, _, cx| {
                if phase == DispatchPhase::Bubble && event.button == MouseButton::Left {
                    _ = released.update(cx, |split, cx| split.released(cx));
                }
            });
        },
    )
    .absolute()
    .size_full()
}

impl Render for Split {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale = window.scale_factor();
        let view = window.viewport_size();
        let whole = (
            (view.width.as_f32() * scale).round(),
            (view.height.as_f32() * scale).round(),
        );
        let layout = self.layout();
        let places = layout.places(whole, scale);
        let mut root = div()
            .relative()
            .size_full()
            .bg(theme::dock())
            .font_family(theme::font())
            .text_color(theme::on_dock())
            .child(follow_mouse(cx));
        for place in &places {
            let last = place.whole.top <= 0. && place.whole.left + place.whole.width >= whole.0 - 1.;
            root = root
                .children(self.header(place, last && self.fullscreen, window, cx))
                .child(self.frame(place, window));
        }
        for (divider, line) in layout.dividers() {
            root = root.child(self.divider(divider, line, window, cx));
        }
        root.when(self.fullscreen, |root| root.child(self.buttons(cx)))
    }
}

/// Where the mouse is in this area, in parts of it. `None` outside.
pub fn part_of(area: Monitor) -> Option<(f32, f32)> {
    let mouse = overlay::mouse()?;
    area.contains(mouse).then(|| {
        let x = (mouse.0 - area.left) as f32 / area.width.max(1) as f32;
        (x, (mouse.1 - area.top) as f32 / area.height.max(1) as f32)
    })
}
