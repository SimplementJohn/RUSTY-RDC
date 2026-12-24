//! Which kind of file to write: ours, with the look of the server, or the one every Remote Desktop program reads.

use gpui_kit::*;
use rdpfile::Group;
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{button, pressable, text},
};
use win::icons::Icon;

use crate::{Format, frame::Closer, parts};

pub const WIDTH: f32 = 440.;

pub struct FormatForm {
    choices: Vec<Format>,
    closer: Closer<Format>,
}

impl FormatForm {
    pub fn new(choices: Vec<Format>, closer: Closer<Format>) -> Self {
        Self { choices, closer }
    }

    fn choice(&self, format: Format, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let ours = format != Format::Windows;
        let recommended = self.choices.first() == Some(&format);
        let (id, title, lines) = match format {
            Format::Every(count) => (
                "every",
                if count > Group::MAX_MEMBERS {
                    tr(
                        "Jusqu’à {} serveurs dans un fichier (.rrdp)",
                        "Up to {} servers in one file (.rrdp)",
                    )
                } else {
                    tr(
                        "Mes {} serveurs dans un fichier (.rrdp)",
                        "My {} servers in one file (.rrdp)",
                    )
                }
                .replace("{}", &count.min(Group::MAX_MEMBERS).to_string()),
                [
                    tr(
                        "Vous choisissez lesquels. Garde les noms, couleurs et logos.",
                        "You choose which ones. Keeps their names, colours and logos.",
                    ),
                    tr(
                        "Un double-clic les ouvre tous dans le dock. RUSTY-RDC seulement.",
                        "A double-click opens them all in the dock. RUSTY-RDC only.",
                    ),
                ],
            ),
            Format::Rusty => (
                "rusty",
                tr(
                    "Ce serveur, avec son apparence (.rrdp)",
                    "This server, with its look (.rrdp)",
                )
                .to_owned(),
                [
                    tr(
                        "Garde aussi le nom, la couleur, le logo et les étiquettes. Pas la note.",
                        "Also keeps the name, the colour, the logo and the tags. Not the note.",
                    ),
                    tr("S’ouvre seulement avec RUSTY-RDC.", "Opens with RUSTY-RDC only."),
                ],
            ),
            Format::Windows => (
                "windows",
                tr(
                    "Cet ordinateur, pour Windows (.rdp)",
                    "This computer, for Windows (.rdp)",
                )
                .to_owned(),
                [
                    tr(
                        "Réglages de connexion seuls, un ordinateur par fichier.",
                        "Connection settings only, one computer a file.",
                    ),
                    tr(
                        "S’ouvre aussi avec Connexion Bureau à distance de Windows.",
                        "Also opens with Remote Desktop Connection of Windows.",
                    ),
                ],
            ),
        };
        let icon = if ours {
            ui_kit::icon::logo(32., window)
        } else {
            ui_kit::icon::icon(Icon::ConnectionFile, 32., window)
        };
        let badge = recommended.then(|| {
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
            .border_color(if recommended {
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
            "Que voulez-vous enregistrer ? Les mots de passe ne sont jamais dans le fichier.",
            "What do you want to save? Passwords are never in the file.",
        );
        let choices = self.choices.clone().into_iter();
        let choices: Vec<_> = choices.map(|format| self.choice(format, window, cx)).collect();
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
