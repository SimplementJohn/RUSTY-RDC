use gpui_kit::*;
use rdpfile::{AudioCapture, AudioPlayback};
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{button, radio},
};

use crate::{
    AudioChoice,
    frame::{Closer, handler},
    parts,
};

pub const WIDTH: f32 = 340.;

pub struct Audio {
    choice: AudioChoice,
    closer: Closer<AudioChoice>,
}

impl Audio {
    pub fn new(choice: AudioChoice, closer: Closer<AudioChoice>) -> Self {
        Self { choice, closer }
    }

    /// One column of radio buttons.
    fn options<T: Copy + PartialEq + 'static>(
        options: &[(&'static str, T)],
        current: T,
        set: fn(&mut AudioChoice, T),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        parts::column(7.).children(options.iter().map(|&(label, value)| {
            let select = handler(cx, move |this: &mut Self, (), _, _| set(&mut this.choice, value));
            let radio = radio(label, label, current == value, true, select, window, cx);
            div().w_full().child(radio)
        }))
    }
}

impl Render for Audio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let playback = Self::options(
            &[
                (
                    tr("&Lire sur cet ordinateur", "&Play on this computer"),
                    AudioPlayback::ThisComputer,
                ),
                (tr("Ne &pas lire", "Do &not play"), AudioPlayback::Never),
                (
                    tr("Lire sur l’ordinateur &distant", "Play on &remote computer"),
                    AudioPlayback::RemoteComputer,
                ),
            ],
            self.choice.playback,
            |choice, playback| choice.playback = playback,
            window,
            cx,
        );
        let capture = Self::options(
            &[
                (
                    tr("&Enregistrer à partir de cet ordinateur", "Record &from this computer"),
                    AudioCapture::ThisComputer,
                ),
                (tr("Ne pas en&registrer", "&Do not record"), AudioCapture::Never),
            ],
            self.choice.capture,
            |choice, capture| choice.capture = capture,
            window,
            cx,
        );
        let accept = handler(cx, |this: &mut Self, (), window, cx| {
            this.closer.close(Some(this.choice.clone()), window, cx);
        });
        let ok = button("ok", "OK", true, true, accept, window, cx);
        let cancel = button(
            "cancel",
            tr("Annuler", "Cancel"),
            false,
            true,
            self.closer.cancel(),
            window,
            cx,
        );
        parts::column(0.)
            .child(
                parts::column(10.)
                    .p(theme::dp(parts::MARGIN))
                    .pb_0()
                    .child(parts::group(
                        tr("Lecture audio à distance", "Remote audio playback"),
                        playback,
                    ))
                    .child(parts::group(
                        tr("Enregistrement audio à distance", "Remote audio recording"),
                        capture,
                    )),
            )
            .child(parts::buttons([ok, cancel]))
    }
}
