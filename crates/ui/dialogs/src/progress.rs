use std::time::Duration;

use gpui_kit::*;
use tokio::sync::oneshot;
use ui_kit::{i18n::tr, theme, widgets::button};

use crate::{frame::Closer, parts};

pub const WIDTH: f32 = 400.;
/// Width of the moving part, as a share of the bar.
const PART: f32 = 0.3;

pub struct ProgressView {
    host: String,
    closer: Closer<()>,
}

impl ProgressView {
    /// Closes when the other end of `alive` is dropped.
    pub fn new(
        host: String,
        alive: oneshot::Receiver<()>,
        closer: Closer<()>,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        cx.spawn_in(window, async move |this, cx| {
            // Nothing is ever sent.
            _ = alive.await;
            // An error: the user closed it first.
            _ = this.update_in(cx, |this, window, cx| this.closer.close(Some(()), window, cx));
        })
        .detach();
        Self { host, closer }
    }
}

impl Render for ProgressView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let cancel = button(
            "cancel",
            tr("Annuler", "Cancel"),
            false,
            true,
            self.closer.cancel(),
            window,
            cx,
        );
        let moving = div()
            .absolute()
            .top_0()
            .bottom_0()
            .w(relative(PART))
            .bg(theme::accent())
            .with_animation(
                "moving",
                Animation::new(Duration::from_millis(1800)).repeat(),
                |part, progress| part.left(relative(progress * (1. + PART) - PART)),
            );
        let bar = div()
            .relative()
            .w_full()
            .h(theme::dp(6.))
            .overflow_hidden()
            .bg(theme::border())
            .child(moving);
        let target = tr("Connexion à : {host}", "Connecting to: {host}").replace("{host}", &self.host);
        parts::column(0.)
            .child(
                parts::message_body(12.)
                    .child(parts::heading(target, 15.))
                    .child(parts::paragraph(tr(
                        "Lancement de la connexion à distance...",
                        "Initiating remote connection...",
                    )))
                    .child(bar),
            )
            .child(parts::buttons([cancel]))
    }
}
