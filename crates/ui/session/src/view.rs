//! One window of a session: the picture, and what lies above it.

use std::{rc::Rc, time::Instant};

use gpui_kit::*;
use rdpfile::KeyboardHook;
use ui_kit::{
    bar::{self, Bar},
    i18n::tr,
    theme, widgets,
};
use win::keyboard::Capture;

use crate::{input::Input, native, pins, placement::Placement, remote::Remote, stats};

pub struct SessionView {
    remote: Entity<Remote>,
    /// 0 for the main window, else the place of its monitor.
    index: usize,
    hwnd: isize,
    input: Rc<Input>,
    capture: Option<Capture>,
    /// For the main window, unless the settings turn it off.
    bar: Option<Bar>,
    bar_leaves: Option<Task<()>>,
    was_reconnecting: bool,
    /// The user moves a pinned chart.
    pin: Option<pins::Drag>,
}

impl SessionView {
    pub fn new(remote: Entity<Remote>, index: usize, hwnd: isize, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let shared = remote.read(cx);
        let input = Rc::new(Input::new(
            shared.session.clone(),
            shared.cursor.clone(),
            shared.toggle.clone(),
        ));
        let has_bar = index == 0 && shared.options.settings.connection_bar;
        theme::follow_windows(window, cx);
        native::hook(hwnd, input.clone());
        let on_key = {
            let input = input.clone();
            move |key| input.key(key)
        };
        #[cfg(windows)]
        let capture = Capture::install(hwnd, on_key);
        // GPUI takes a grab of the keyboard for a loss of it.
        #[cfg(target_os = "linux")]
        let capture = Capture::install(hwnd, on_key, {
            let input = input.clone();
            move |focused| {
                if focused {
                    input.activated()
                } else {
                    input.deactivated()
                }
            }
        });
        let capture = capture
            .inspect_err(|error| log::error!("the keyboard is not available in the session: {error}"))
            .ok();

        cx.observe(&remote, |view, _, cx| view.remote_changed(cx)).detach();
        #[cfg(windows)]
        cx.observe_window_activation(window, |view, window, _| {
            if window.is_window_active() {
                view.input.activated();
            } else {
                view.input.deactivated();
            }
        })
        .detach();
        window.on_window_should_close(cx, {
            let remote = remote.downgrade();
            move |_, cx| {
                // It closes this window with the others.
                _ = remote.update(cx, |remote, cx| remote.finish(None, cx));
                false
            }
        });

        let mut view = Self {
            remote,
            index,
            hwnd,
            input,
            capture,
            bar: has_bar.then(Bar::default),
            bar_leaves: None,
            was_reconnecting: false,
            pin: None,
        };
        view.remote_changed(cx);
        view
    }

    fn remote_changed(&mut self, cx: &mut Context<Self>) {
        let remote = self.remote.read(cx);
        let reconnecting = remote.reconnecting.is_some();
        if let Some(capture) = &self.capture {
            let grab = match remote.options.settings.keyboard {
                KeyboardHook::ThisComputer => false,
                KeyboardHook::RemoteComputer => true,
                KeyboardHook::FullScreenOnly => remote.is_fullscreen(),
            };
            // Nothing receives them while the connection is lost.
            capture.grab_system_keys(grab && !reconnecting);
        }
        if self.was_reconnecting && !reconnecting {
            self.input.activated();
        }
        self.was_reconnecting = reconnecting;
        self.input.set_tiles(self.remote.read(cx).tiles);
        cx.notify();
    }

    /// It stays where it is.
    fn drop_pin(&mut self, cx: &mut Context<Self>) {
        if self.pin.take().is_some() {
            self.remote
                .update(cx, |remote, cx| remote.set_pins(remote.options.pins, cx));
        }
    }

    fn mouse_moved(&mut self, event: &MouseMoveEvent, free: bool, window: &mut Window, cx: &mut Context<Self>) {
        let width = window.viewport_size().width.as_f32();
        if let Some(bar) = self.bar.as_mut().filter(|bar| bar.is_grabbed()) {
            if event.pressed_button == Some(MouseButton::Left) {
                bar.drag(event.position.x.as_f32(), width);
                let place = physical(event.position, window);
                let pulled = self.remote.update(cx, |remote, cx| {
                    let mouse = remote.on_screen(place);
                    mouse.is_some_and(|mouse| remote.pull_to(mouse, cx))
                });
                if pulled {
                    bar.release();
                }
                return cx.notify();
            }
            // The release went to another program.
            bar.release();
        }
        if let Some(drag) = self.pin {
            if event.pressed_button == Some(MouseButton::Left) {
                let size = window.viewport_size();
                return self.remote.update(cx, |remote, cx| {
                    let pins = drag.moved(event.position, remote.options.pins, size);
                    remote.move_pins(pins, cx);
                });
            }
            self.drop_pin(cx);
        }
        let (x, y) = physical(event.position, window);
        if self.input.mouse_move(x, y, free) {
            let hwnd = self.hwnd;
            // Before GPUI sets a pointer of its own in place of ours, then after.
            #[cfg(target_os = "linux")]
            native::refresh_cursor(hwnd);
            cx.spawn(async move |_, _| native::refresh_cursor(hwnd)).detach();
        }
        let Some(bar) = &mut self.bar else { return };
        if !self.remote.read(cx).fullscreen || self.input.is_dragging() {
            return;
        }
        let now = Instant::now();
        if bar.mouse_move(event.position.x.as_f32(), event.position.y.as_f32(), width, now) {
            self.bar_leaves = bar.leaves_in(now).map(|delay| {
                cx.spawn(async move |this, cx| {
                    cx.background_executor().timer(delay).await;
                    _ = this.update(cx, |_, cx| cx.notify());
                })
            });
            cx.notify();
        }
    }

    fn picture(
        &self,
        placement: Placement,
        client: (u32, u32),
        window: &Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let remote = self.remote.read(cx);
        let mut tiles = remote.picture.visible(placement, client, window.scale_factor());
        if let Some(slide) = remote.slide.as_ref().filter(|_| self.index == 0) {
            let (leaves, comes) = slide.offsets(Instant::now());
            let height = window.viewport_size().height;
            let mut others = slide.tiles();
            for (tiles, offset) in [(&mut tiles, comes), (&mut others, leaves)] {
                for (bounds, _) in tiles {
                    bounds.origin.y += height * offset;
                }
            }
            tiles.append(&mut others);
        }
        let input = self.input.clone();
        let view = cx.weak_entity();
        let released = view.clone();
        canvas(
            |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
            move |_, hitbox, window, _| {
                for (bounds, tile) in tiles {
                    tile.paint(bounds, window);
                }
                let area = hitbox.id;
                window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let free = area.is_hovered(window);
                        _ = view.update(cx, |view, cx| view.mouse_moved(event, free, window, cx));
                    }
                });
                window.on_mouse_event({
                    let input = input.clone();
                    move |event: &MouseDownEvent, phase, window, _| {
                        if phase == DispatchPhase::Bubble {
                            let (x, y) = physical(event.position, window);
                            input.mouse_down(button(event.button), x, y, area.is_hovered(window));
                        }
                    }
                });
                #[cfg(target_os = "linux")]
                window.on_mouse_event({
                    let input = input.clone();
                    move |event: &ScrollEvent, phase, window, _| {
                        if phase == DispatchPhase::Bubble && area.is_hovered(window) {
                            input.scroll(event.delta, physical(event.position, window));
                        }
                    }
                });
                window.on_mouse_event(move |event: &MouseUpEvent, phase, window, cx| {
                    if phase == DispatchPhase::Bubble {
                        let (x, y) = physical(event.position, window);
                        _ = released.update(cx, |view, cx| {
                            view.drop_pin(cx);
                            if let Some(bar) = view.bar.as_mut().filter(|bar| bar.is_grabbed()) {
                                bar.release();
                                view.remote.update(cx, |remote, cx| {
                                    if let Some(mouse) = remote.on_screen((x, y)) {
                                        remote.go_to(mouse, cx);
                                    }
                                });
                            }
                        });
                        input.mouse_up(button(event.button), x, y);
                    }
                });
            },
        )
        .absolute()
        .size_full()
    }

    fn connection_bar(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let bar = self.bar.as_mut()?;
        let remote = self.remote.read(cx);
        if !remote.fullscreen {
            return None;
        }
        let now = Instant::now();
        bar.update(now);
        if bar.is_sliding() {
            window.request_animation_frame();
        }
        let actions = bar::Actions {
            pin: Box::new(cx.listener(|view, _, _, cx| {
                if let Some(bar) = &mut view.bar {
                    bar.toggle_pin();
                    cx.notify();
                }
            })),
            stats: Box::new(cx.listener(|view, _, _, cx| {
                view.remote.update(cx, |remote, cx| remote.toggle_stats(cx));
            })),
            grab: Box::new(cx.listener(|view, event: &MouseDownEvent, window, cx| {
                // As on a title bar.
                if event.click_count == 2 {
                    return view.remote.update(cx, |remote, cx| remote.toggle_fullscreen(cx));
                }
                if let Some(bar) = &mut view.bar {
                    bar.grab(event.position.x.as_f32(), window.viewport_size().width.as_f32());
                }
            })),
            files: None,
            all_monitors: remote.can_span().then(|| {
                Box::new(cx.listener(|view, _: &ClickEvent, _, cx| {
                    view.remote.update(cx, |remote, cx| remote.toggle_all_monitors(cx));
                })) as _
            }),
            minimize: Box::new(|_, window, _| window.minimize_window()),
            restore: Box::new(cx.listener(|view, _, _, cx| {
                view.remote.update(cx, |remote, cx| remote.toggle_fullscreen(cx));
            })),
            close: Box::new(cx.listener(|view, _, _, cx| {
                view.remote.update(cx, |remote, cx| remote.finish(None, cx));
            })),
        };
        let look = bar::Look {
            title: remote.options.title.clone(),
            face: remote.options.face.clone(),
            round_trip: remote.round_trip,
            stats_keys: "Alt+S",
            pinned: bar.is_pinned(),
            position: bar.position(now),
            left: bar.left(window.viewport_size().width.as_f32()),
            on_all_monitors: remote.spans(),
        };
        (look.position > 0.).then(|| bar::draw(look, actions, window))
    }

    /// In the main window.
    fn stats(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (history, facts) = self.remote.read(cx).stats().filter(|_| self.index == 0)?;
        let close = Box::new(cx.listener(|view, _: &ClickEvent, _, cx| {
            view.remote.update(cx, |remote, cx| remote.toggle_stats(cx));
        }));
        let remote = self.remote.downgrade();
        let set_udp = Rc::new(move |on, _: &mut Window, cx: &mut App| {
            _ = remote.update(cx, |remote, cx| remote.set_udp(on, cx));
        });
        let remote = self.remote.downgrade();
        let set_pins = Rc::new(move |pins, _: &mut Window, cx: &mut App| {
            _ = remote.update(cx, |remote, cx| remote.set_pins(pins, cx));
        });
        let actions = stats::Actions {
            close,
            set_udp,
            set_pins,
        };
        let panel = stats::draw(&history.borrow(), facts, actions, window, cx);
        Some(panel)
    }

    /// In the main window too.
    fn pinned(&self, window: &Window, cx: &mut Context<Self>) -> Vec<impl IntoElement + use<>> {
        let remote = self.remote.read(cx);
        let Some((history, pins)) = remote.pinned().filter(|_| self.index == 0) else {
            return Vec::new();
        };
        let this = cx.weak_entity();
        let grab: pins::Grab = Rc::new(move |graph, mouse, window, cx| {
            _ = this.update(cx, |view, cx| {
                let pins = view.remote.read(cx).options.pins;
                view.pin = pins::Drag::start(graph, mouse, pins, window.viewport_size());
            });
        });
        // Fixed once the panel is closed.
        let grab = remote.is_stats_open().then_some(&grab);
        pins::draw(&history.borrow(), pins, window.viewport_size(), grab)
    }

    /// Above the last picture, while the connection is lost.
    fn reconnecting(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let (attempt, maximum) = self.remote.read(cx).reconnecting?;
        let message = (self.index == 0).then(|| {
            let remote = self.remote.downgrade();
            let cancel = widgets::button(
                "cancel",
                tr("Annuler", "Cancel"),
                // Not the default: the user may be typing when the connection drops.
                false,
                true,
                Rc::new(move |(), _, cx| {
                    _ = remote.update(cx, |remote, cx| remote.finish(None, cx));
                }),
                window,
                cx,
            );
            let attempts = format!(
                "{} {attempt} {} {maximum}",
                tr("Tentative de connexion :", "Connection attempt:"),
                tr("sur", "of")
            );
            div()
                .w(theme::dp(380.))
                .p(px(16.))
                .flex()
                .flex_col()
                .gap(px(12.))
                .border_1()
                .border_color(theme::border())
                .bg(theme::popup())
                .text_color(theme::text())
                .font_family(theme::font())
                .text_size(theme::text_size())
                .line_height(theme::line_height())
                .child(tr(
                    "La connexion a été perdue. Tentative de reconnexion à votre session...",
                    "The connection has been lost. Attempting to reconnect to your session...",
                ))
                .child(SharedString::from(attempts))
                .child(
                    div()
                        .flex()
                        .justify_end()
                        .child(div().w(theme::dp(75.)).h(theme::dp(23.)).child(cancel)),
                )
        });
        Some(
            div()
                .absolute()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(rgba(0x00000099))
                .children(message),
        )
    }
}

impl Render for SessionView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scale_factor = window.scale_factor();
        let viewport = window.viewport_size();
        let side = |length: Pixels| (length.as_f32() * scale_factor).round() as u32;
        let client = (side(viewport.width), side(viewport.height));
        let index = self.index;
        if index == 0 {
            let now = Instant::now();
            let over = self
                .remote
                .update(cx, |remote, _| remote.slide.take_if(|slide| slide.is_over(now)));
            if let Some(slide) = over {
                slide.release(window, cx);
            }
            if self.remote.read(cx).slide.is_some() {
                window.request_animation_frame();
            }
        }
        let (placement, live) = self.remote.update(cx, |remote, cx| {
            let session = remote.session.clone();
            remote.picture.refresh(&session, window, cx);
            if index == 0 {
                remote.follow_window(client, (scale_factor * 100.).round() as u32);
            }
            (remote.placement(index, client), remote.reconnecting.is_none())
        });
        self.input.update(placement, live);

        let ground = div().relative().size_full().overflow_hidden();
        // They are for the session, not for the button that was clicked last.
        #[cfg(target_os = "linux")]
        let ground = ground
            .capture_key_down(move |_, _, cx| {
                if live {
                    cx.stop_propagation()
                }
            })
            .capture_key_up(move |_, _, cx| {
                if live {
                    cx.stop_propagation()
                }
            });
        ground
            // Around a desktop smaller than the window.
            .bg(theme::surround())
            .child(self.picture(placement, client, window, cx))
            .children(self.reconnecting(window, cx))
            .children(self.stats(window, cx))
            // Above the panel: they can be moved away from it.
            .children(self.pinned(window, cx))
            .children(self.connection_bar(window, cx))
    }
}

/// GPUI counts in logical pixels; the session in pixels of the screen.
fn physical(position: Point<Pixels>, window: &Window) -> (f32, f32) {
    let scale_factor = window.scale_factor();
    let axis = |value: Pixels| (value.as_f32() * scale_factor).round();
    (axis(position.x), axis(position.y))
}

fn button(button: MouseButton) -> engine::MouseButton {
    match button {
        MouseButton::Left => engine::MouseButton::Left,
        MouseButton::Right => engine::MouseButton::Right,
        MouseButton::Middle => engine::MouseButton::Middle,
        MouseButton::Navigate(NavigationDirection::Back) => engine::MouseButton::Back,
        MouseButton::Navigate(NavigationDirection::Forward) => engine::MouseButton::Forward,
    }
}
