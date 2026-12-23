use engine::{CertificateInfo, CertificateReply};
use gpui_kit::*;
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{button, checkbox},
};
use win::icons::Icon;

use crate::{
    frame::{Closer, handler},
    parts,
};

pub const WIDTH: f32 = 460.;

pub struct Certificate {
    info: CertificateInfo,
    do_not_ask: bool,
    closer: Closer<(CertificateReply, bool)>,
}

impl Certificate {
    pub fn new(info: CertificateInfo, closer: Closer<(CertificateReply, bool)>) -> Self {
        Self {
            info,
            do_not_ask: false,
            closer,
        }
    }

    fn facts(&self) -> Div {
        let host = if self.info.gateway {
            tr("Passerelle Bureau à distance :", "Remote Desktop Gateway:")
        } else {
            tr("Ordinateur distant :", "Remote computer:")
        };
        let rows = [
            (host, self.info.host.clone()),
            (
                tr("Nom dans le certificat :", "Name in the certificate:"),
                self.info.subject.clone(),
            ),
            (tr("Émis par :", "Issued by:"), self.info.issuer.clone()),
            (
                tr("Empreinte SHA-256 :", "SHA-256 fingerprint:"),
                grouped(&self.info.fingerprint),
            ),
        ];
        parts::column(6.).children(rows.into_iter().enumerate().map(|(index, (caption, value))| {
            div()
                .w_full()
                .flex()
                .gap(theme::dp(8.))
                .child(div().flex_none().w(theme::dp(140.)).child(parts::paragraph(caption)))
                // The server chooses these texts: a long one must not push the question away.
                .child(div().flex_1().min_w_0().child(parts::technical(
                    ["host", "subject", "issuer", "fingerprint"][index],
                    value,
                )))
        }))
    }
}

/// Groups of four characters, eight on a line: easier to compare.
fn grouped(fingerprint: &str) -> String {
    let mut text = String::new();
    for (index, character) in fingerprint.chars().enumerate() {
        match index {
            0 => {}
            _ if index % 32 == 0 => text.push('\n'),
            _ if index % 4 == 0 => text.push(' '),
            _ => {}
        }
        text.push(character);
    }
    text
}

impl Render for Certificate {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let question = if self.info.gateway {
            tr(
                "Impossible de vérifier l’identité de la passerelle Bureau à distance. Voulez-vous quand même vous \
                 connecter ?",
                "The identity of the Remote Desktop Gateway cannot be verified. Do you want to connect anyway?",
            )
        } else {
            tr(
                "Impossible de vérifier l’identité de l’ordinateur distant. Voulez-vous quand même vous connecter ?",
                "The identity of the remote computer cannot be verified. Do you want to connect anyway?",
            )
        };
        let risk = tr(
            "Le certificat de sécurité n’a pas pu être authentifié. Il peut être risqué de continuer.",
            "The security certificate could not be authenticated. It may be unsafe to proceed.",
        );
        let copy = handler(cx, |this: &mut Self, (), _, cx| {
            cx.write_to_clipboard(ClipboardItem::new_string(this.info.fingerprint.clone()));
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
        let do_not_ask = checkbox(
            "do-not-ask",
            tr(
                "Ne pas me &redemander pour les connexions à cet ordinateur",
                "&Don’t ask me again for connections to this computer",
            ),
            self.do_not_ask,
            true,
            handler(cx, |this, checked, _, _| this.do_not_ask = checked),
            window,
            cx,
        );
        let yes = handler(cx, |this: &mut Self, (), window, cx| {
            let answer = (CertificateReply::Accept, this.do_not_ask);
            this.closer.close(Some(answer), window, cx);
        });
        let yes = button("yes", tr("&Oui", "&Yes"), false, true, yes, window, cx);
        // Only an acceptance is remembered, as in mstsc.
        let no = handler(cx, |this: &mut Self, (), window, cx| {
            this.closer.close(Some((CertificateReply::Reject, false)), window, cx);
        });
        let no = button("no", tr("&Non", "&No"), true, true, no, window, cx);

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
                parts::column(8.)
                    .px(theme::dp(parts::MARGIN))
                    .child(parts::group(
                        tr("Certificat", "Certificate"),
                        parts::column(8.).child(self.facts()).child(
                            div()
                                .w_full()
                                .flex()
                                .justify_end()
                                .child(parts::slot(copy).w(theme::dp(120.))),
                        ),
                    ))
                    .child(parts::group(
                        tr("Erreurs de certificat", "Certificate errors"),
                        parts::technical("reason", self.info.reason.clone()),
                    ))
                    .child(div().w_full().child(do_not_ask)),
            )
            .child(parts::buttons([yes, no]))
    }
}

#[cfg(test)]
mod tests {
    use super::grouped;

    #[test]
    fn fingerprint_is_cut_in_groups() {
        assert_eq!(grouped("0123456789AB"), "0123 4567 89AB");
        assert_eq!(grouped("01234"), "0123 4");
        assert_eq!(
            grouped(&"0".repeat(36)),
            "0000 0000 0000 0000 0000 0000 0000 0000\n0000"
        );
    }
}
