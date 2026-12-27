//! The window around every dialog: size from its content, Esc, modality, and one single answer.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use gpui_kit::*;
use ui_kit::{theme, widgets::Handler};

use crate::{Done, native};

struct Slot<T> {
    owner: isize,
    /// The dialog's window, while the owner is disabled for it.
    entered: Cell<Option<isize>>,
    done: RefCell<Option<Done<T>>>,
}

/// Ends a dialog. Whatever closes the window goes through it, and only the first call counts.
pub struct Closer<T>(Rc<Slot<T>>);

impl<T> Clone for Closer<T> {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl<T: 'static> Closer<T> {
    pub fn new(owner: isize, done: Done<T>) -> Self {
        Self(Rc::new(Slot {
            owner,
            entered: Cell::new(None),
            done: RefCell::new(Some(done)),
        }))
    }

    pub fn close(&self, answer: Option<T>, window: &mut Window, cx: &mut App) {
        // The owner is enabled before the window goes: Windows would activate another program otherwise.
        self.settle(answer, cx);
        window.remove_window();
    }

    fn settle(&self, answer: Option<T>, cx: &mut App) {
        let Some(done) = self.0.done.take() else { return };
        let owner = self.0.owner;
        let entered = self.0.entered.take();
        if let Some(dialog) = entered {
            native::leave(owner, dialog);
        }
        done(answer, cx);
        if entered.is_some() {
            cx.spawn(async move |_| native::return_to(owner)).detach();
        }
    }

    fn enter(&self, dialog: isize) {
        self.0.entered.set(Some(dialog));
        native::enter(self.0.owner, dialog);
    }

    /// For a button that gives no answer.
    pub fn cancel(&self) -> Handler<()> {
        let closer = self.clone();
        Rc::new(move |(), window, cx| closer.close(None, window, cx))
    }
}

/// A handler that updates the view and draws it again.
pub fn handler<V: 'static, T: 'static>(
    cx: &Context<V>,
    act: impl Fn(&mut V, T, &mut Window, &mut Context<V>) + 'static,
) -> Handler<T> {
    let view = cx.entity();
    Rc::new(move |value, window, cx| {
        view.update(cx, |view, cx| {
            act(view, value, window, cx);
            cx.notify();
        });
    })
}

struct Frame {
    content: AnyView,
    cancel: Handler<()>,
    focus: FocusHandle,
    width: f32,
    /// Measured at each draw, in logical pixels.
    height: Pixels,
    shown: bool,
}

impl Frame {
    /// The window follows its content, when details open for instance.
    fn measured(&mut self, height: Pixels, window: &Window, cx: &mut Context<Self>) {
        if height == self.height {
            return;
        }
        self.height = height;
        let hwnd = win::window::hwnd(window);
        if !self.shown || hwnd == 0 {
            return;
        }
        let scale = window.scale_factor();
        let physical = |length: f32| (length * scale).round() as u32;
        let (width, height) = (physical(self.width), physical(f32::from(height)));
        // Windows calls GPUI back during the resize: this update must be over by then.
        cx.spawn(async move |_, _| win::window::set_client_size(hwnd, width, height))
            .detach();
    }
}

impl Render for Frame {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let cancel = self.cancel.clone();
        div()
            .track_focus(&self.focus)
            .size_full()
            .overflow_hidden()
            .bg(theme::dialog())
            .on_key_down(move |event, window, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    cancel((), window, cx);
                }
            })
            .child(
                div()
                    .relative()
                    .flex_none()
                    .w(px(self.width))
                    .child(self.content.clone())
                    .child(
                        canvas(
                            move |bounds, window, cx| {
                                this.update(cx, |this, cx| this.measured(bounds.size.height, window, cx));
                            },
                            |_, _, _, _| (),
                        )
                        .absolute()
                        .inset_0(),
                    ),
            )
    }
}

/// Opens the window of a dialog. `build` makes its content, which is `width` logical pixels wide, and focuses a field if
/// it has one to fill in.
pub fn open<T: 'static, V: Render>(
    closer: Closer<T>,
    title: &str,
    width: f32,
    build: impl FnOnce(Closer<T>, &mut Window, &mut Context<V>) -> V + 'static,
    cx: &mut App,
) {
    let width = width * theme::scale();
    let options = WindowOptions {
        // The height is corrected before the window shows.
        window_bounds: Some(WindowBounds::centered(None, size(px(width), px(200.)), cx)),
        titlebar: Some(TitlebarOptions {
            title: Some(title.to_owned().into()),
            ..Default::default()
        }),
        show: false,
        is_resizable: false,
        is_minimizable: false,
        ..Default::default()
    };
    cx.spawn(async move |cx| {
        let answer = closer.clone();
        let opened = cx
            .update(|cx| {
                cx.open_window(options, move |window, cx| {
                    let should_close = answer.clone();
                    window.on_window_should_close(cx, move |_, cx| {
                        should_close.settle(None, cx);
                        true
                    });
                    theme::follow_windows(window, cx);
                    theme::dress(window);
                    ui_kit::host::observe(window, cx, |window, _| theme::dress(window));
                    let focus = cx.focus_handle();
                    focus.focus(window, cx);
                    let cancel = answer.cancel();
                    let released = answer.clone();
                    let content = cx.new(|cx| build(answer, window, cx)).into();
                    cx.new(|cx| {
                        // Closed by the app, or by Windows with its owner.
                        cx.on_release(move |_, cx| released.settle(None, cx)).detach();
                        Frame {
                            content,
                            cancel,
                            focus,
                            width,
                            height: px(0.),
                            shown: false,
                        }
                    })
                })
            })
            .await;
        let frame = match opened {
            Ok(frame) => frame,
            Err(error) => {
                log::error!("a dialog could not open: {error:#}");
                cx.update(|cx| closer.settle(None, cx));
                return;
            }
        };
        let measured = frame.update(cx, |frame, window, _| {
            frame.shown = true;
            (win::window::hwnd(window), f32::from(frame.height))
        });
        // An error: it was closed before it could show.
        if let Ok((hwnd, height)) = measured {
            closer.enter(hwnd);
            if hwnd != 0 {
                native::show_over(hwnd, closer.0.owner, width, height);
            }
        }
    })
    .detach();
}
