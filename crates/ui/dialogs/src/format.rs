//! Which kind of file to write: ours, with the look of the server, or the one every Remote Desktop program reads.

use gpui_kit::*;
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{button, pressable, text},
};
use win::icons::Icon;

use crate::{Format, frame::Closer, parts};

pub const WIDTH: f32 = 440.;

pub struct FormatForm {
    closer: Closer<Format>,
}

impl FormatForm {
    pub fn new(closer: Closer<Format>) -> Self {
        Self { closer }
    }

    fn choice(&self, format: Format, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let ours = format == Format::Rusty;
        let (id, icon, title, lines) = if ours {
            (
                "rusty",
                Icon::App,
                tr("Fichier RUSTY-RDC (.rrdp)", "RUSTY-RDC file (.rrdp)"),
                [
                    tr(
                        "Garde aussi le nom, la couleur, le logo et les étiquettes. Pas la note.",
                        "Also keeps the name, the colour, the logo and the tags. Not the note.",
                    ),
                    tr(
                        "Peut contenir plusieurs serveurs. S’ouvre seulement avec RUSTY-RDC.",
                        "Can hold several servers. Opens with RUSTY-RDC only.",
                    ),
                ],
            )
        } else {
            (
                "windows",
                Icon::ConnectionFile,
                tr("Fichier Windows (.rdp)", "Windows file (.rdp)"),
                [
                    tr(
                        "Réglages de connexion seuls, un serveur par fichier.",
                        "Connection settings only, one server a file.",
                    ),
                    tr(
                        "S’ouvre aussi avec Connexion Bureau à distance de Windows.",
                        "Also opens with Remote Desktop Connection of Windows.",
                    ),
                ],
            )
        };
        let icon = if ours {
            ui_kit::icon::logo(32., window)
        } else {
            ui_kit::icon::icon(icon, 32., window)
        };
        let badge = ours.then(|| {
            div()
                .flex_none()
                .px(theme::dp(6.))
                .rounded_full()
                .border_1()
                .border_color(theme::focus_border())
                .child(text(tr("Conseillé", "Recommended"), theme::text()))
        });
        let content = div()
            .w_full()
            .flex()
            .items_center()
            .gap(theme::dp(12.))
            .p(theme::dp(10.))
            .rounded(theme::dp(6.))
            .border_1()
            .border_color(if ours {
                theme::focus_border()
            } else {
                theme::control_border()
            })
            .bg(theme::control())
            .hover(|style| style.bg(theme::button_hover()).border_color(theme::focus_border()))
            .child(div().flex_none().child(icon))
            .child(
                parts::column(2.)
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(theme::dp(8.))
                            .child(text(title, theme::text()))
                            .children(badge),
                    )
                    .children(lines.map(|line| text(line, theme::disabled_text()))),
            );
        pressable(id, content, window, cx)
            .w_full()
            .on_click(cx.listener(move |this, _, window, cx| this.closer.close(Some(format), window, cx)))
            .into_any_element()
    }
}

impl Render for FormatForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let intro = tr(
            "Dans quel format enregistrer ? Les mots de passe ne sont jamais dans le fichier.",
            "Which kind of file? Passwords are never in it.",
        );
        let choices = [Format::Rusty, Format::Windows].map(|format| self.choice(format, window, cx));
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
                parts::message_body(10.)
                    .child(text(intro, theme::text()))
                    .children(choices),
            )
            .child(parts::buttons([cancel]))
    }
}
