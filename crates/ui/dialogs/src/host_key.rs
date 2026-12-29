//! Whether an SSH server is the one the user means. Closing the window means no.

use gpui_kit::*;
use ui_kit::{i18n::tr, theme, widgets::button};
use win::icons::Icon;

use crate::{
    HostKeyQuestion,
    frame::{Closer, handler},
    parts,
};

pub const WIDTH: f32 = 520.;

pub struct HostKeyForm {
    asked: HostKeyQuestion,
    closer: Closer<()>,
}

impl HostKeyForm {
    pub fn new(asked: HostKeyQuestion, closer: Closer<()>) -> Self {
        Self { asked, closer }
    }

    fn facts(&self) -> Div {
        let asked = &self.asked;
        let mut rows = vec![
            ("host", tr("Serveur :", "Server:"), asked.host.clone()),
            (
                "algorithm",
                tr("Type de clé :", "Kind of key:"),
                asked.algorithm.clone(),
            ),
            (
                "fingerprint",
                tr("Empreinte SHA-256 :", "SHA-256 fingerprint:"),
                asked.fingerprint.clone(),
            ),
        ];
        if let Some(known) = &asked.known {
            rows.push(("known", tr("Empreinte connue :", "Known fingerprint:"), known.clone()));
        }
        parts::column(6.).children(rows.into_iter().map(|(id, caption, value)| {
            div()
                .w_full()
                .flex()
                .gap(theme::dp(8.))
                .child(div().flex_none().w(theme::dp(125.)).child(parts::paragraph(caption)))
                .child(div().flex_1().min_w_0().child(parts::technical(id, value)))
        }))
    }
}

impl Render for HostKeyForm {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let changed = self.asked.known.is_some();
        let (question, risk) = if changed {
            (
                tr(
                    "Attention : la clé de ce serveur a changé. Voulez-vous quand même vous connecter ?",
                    "Warning: the key of this server has changed. Do you want to connect anyway?",
                ),
                tr(
                    "Le serveur a peut-être été réinstallé. Mais quelqu’un peut aussi se faire passer pour lui et lire \
                     votre mot de passe. Dans le doute, répondez Non et demandez à son administrateur.",
                    "The server may have been installed again. But somebody may also pretend to be it and read your \
                     password. If in doubt, answer No and ask its administrator.",
                ),
            )
        } else {
            (
                tr(
                    "Première connexion à ce serveur. Est-ce bien le bon ?",
                    "First connection to this server. Is it the right one?",
                ),
                tr(
                    "Comparez l’empreinte avec celle donnée par son administrateur. Si vous répondez Oui, elle est \
                     retenue, et vous serez prévenu si elle change.",
                    "Compare the fingerprint with the one its administrator gives. If you answer Yes, it is \
                     remembered, and you will be warned if it changes.",
                ),
            )
        };
        let copy = handler(cx, |this: &mut Self, (), _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(this.asked.fingerprint.clone()));
        });
        let copy = button(
            "copy",
            tr("&Copier l’empreinte", "&Copy fingerprint"),
            false,
            true,
            copy,
            window,
            cx,
        );
        let yes = handler(cx, |this: &mut Self, (), window, cx| {
            this.closer.close(Some(()), window, cx);
        });
        let yes = button("yes", tr("&Oui", "&Yes"), false, true, yes, window, cx);
        let no = button("no", tr("&Non", "&No"), true, true, self.closer.cancel(), window, cx);
        parts::column(10.)
            .child(
                parts::message_body(0.).child(parts::beside_icon(
                    Icon::Warning,
                    32.,
                    parts::column(8.)
                        .child(parts::heading(question, 15.))
                        .child(parts::paragraph(risk)),
                    window,
                )),
            )
            .child(
                parts::column(8.).px(theme::dp(parts::MARGIN)).child(parts::group(
                    tr("Clé du serveur", "Key of the server"),
                    parts::column(8.).child(self.facts()).child(
                        div()
                            .w_full()
                            .flex()
                            .justify_end()
                            .child(parts::slot(copy).w(theme::dp(120.))),
                    ),
                )),
            )
            .child(parts::buttons([yes, no]))
    }
}
