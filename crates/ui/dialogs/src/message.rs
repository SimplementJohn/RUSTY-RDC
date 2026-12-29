//! Messages: plain ones, questions, and why a connection failed.

use engine::FailureKind;
use gpui_kit::*;
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{button, disclosure},
};
use win::icons::Icon;

use crate::{
    frame::{Closer, handler},
    parts,
};

pub const WIDTH: f32 = 400.;
pub const FAILURE_WIDTH: f32 = 440.;

pub struct Message {
    text: SharedString,
    question: bool,
    closer: Closer<()>,
}

impl Message {
    pub fn new(text: String, question: bool, closer: Closer<()>) -> Self {
        Self {
            text: text.into(),
            question,
            closer,
        }
    }
}

impl Render for Message {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let accept = handler(cx, |this: &mut Self, (), window, cx| {
            this.closer.close(Some(()), window, cx)
        });
        let text = parts::paragraph(self.text.clone());
        let (body, buttons) = if self.question {
            let yes = button("yes", tr("&Oui", "&Yes"), true, true, accept, window, cx);
            let no = button("no", tr("&Non", "&No"), false, true, self.closer.cancel(), window, cx);
            // The text is centred on the icon while it is shorter.
            let text = div().min_h(theme::dp(32.)).flex().items_center().child(text);
            (parts::beside_icon(Icon::Warning, 32., text, window), vec![yes, no])
        } else {
            (text, vec![button("ok", "OK", true, true, accept, window, cx)])
        };
        parts::column(0.)
            .child(parts::message_body(0.).child(body))
            .child(parts::buttons(buttons))
    }
}

pub struct FailureMessage {
    text: String,
    detail: String,
    expanded: bool,
    closer: Closer<()>,
}

impl FailureMessage {
    pub fn new(text: String, detail: String, closer: Closer<()>) -> Self {
        Self {
            text,
            detail,
            expanded: false,
            closer,
        }
    }
}

impl Render for FailureMessage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let accept = handler(cx, |this: &mut Self, (), window, cx| {
            this.closer.close(Some(()), window, cx)
        });
        let details = (!self.detail.is_empty()).then(|| {
            let title = if self.expanded {
                tr("Masquer les &détails", "Hide &details")
            } else {
                tr("Afficher les &détails", "Show &details")
            };
            let toggle = handler(cx, |this: &mut Self, (), _, _| this.expanded = !this.expanded);
            disclosure("details", title, self.expanded, true, toggle, window, cx)
        });
        let detail = self.expanded.then(|| {
            let copy = handler(cx, |this: &mut Self, (), _, cx| {
                cx.write_to_clipboard(ClipboardItem::new_string(this.detail.clone()));
            });
            let copy = button("copy", tr("&Copier", "&Copy"), false, true, copy, window, cx);
            parts::column(8.)
                .px(theme::dp(parts::MARGIN))
                .pb(theme::dp(parts::MARGIN))
                .child(parts::technical("detail", self.detail.clone()))
                .child(parts::slot(copy).w(theme::dp(80.)))
        });
        let ok = button("ok", "OK", true, true, accept, window, cx);
        parts::column(0.)
            .child(parts::message_body(0.).child(parts::beside_icon(
                Icon::Error,
                32.,
                parts::paragraph(self.text.clone()),
                window,
            )))
            .child(
                parts::bar()
                    .child(div().flex_1().children(details))
                    .child(parts::slot(ok)),
            )
            .children(detail)
    }
}

pub fn explain_ssh(kind: ssh::FailureKind) -> &'static str {
    use ssh::FailureKind as Kind;
    match kind {
        Kind::Unknown => tr(
            "Le serveur « {host} » est introuvable. Vérifiez son nom.",
            "The server “{host}” cannot be found. Check its name.",
        ),
        Kind::Unreachable => tr(
            "Le serveur « {host} » ne répond pas. Vérifiez qu’il est allumé, que SSH y est activé, et que le port est \
             le bon.",
            "The server “{host}” does not answer. Check that it is turned on, that SSH is enabled there, and that the \
             port is the right one.",
        ),
        Kind::HostKey => tr(
            "La clé du serveur « {host} » n’a pas été acceptée.",
            "The key of the server “{host}” was not accepted.",
        ),
        Kind::SignIn => tr(
            "Le serveur « {host} » a refusé la connexion.",
            "The server “{host}” refused the sign-in.",
        ),
        Kind::KeyRefused => tr(
            "Le serveur « {host} » n’accepte pas votre clé. Sa partie publique doit y être ajoutée pour cet \
             utilisateur.",
            "The server “{host}” does not accept your key. Its public part has to be added there for this user.",
        ),
        Kind::KeyFile => tr(
            "Le fichier de clé ne peut pas être lu, ou n’est pas une clé privée.",
            "The key file cannot be read, or is no private key.",
        ),
        Kind::KeyLocked => tr(
            "La phrase secrète de la clé manque ou n’est pas la bonne.",
            "The passphrase of the key is missing or wrong.",
        ),
        Kind::Agent => tr(
            "Aucun agent SSH ne répond sur cet ordinateur, ou il ne contient aucune clé.",
            "No SSH agent answers on this computer, or it holds no key.",
        ),
        Kind::NoKey => tr(
            "Le serveur « {host} » n’accepte aucune des clés de cet ordinateur.",
            "The server “{host}” accepts none of the keys of this computer.",
        ),
        Kind::Lost => tr(
            "La connexion à « {host} » a été perdue.",
            "The connection to “{host}” was lost.",
        ),
        Kind::Protocol => tr(
            "Le serveur « {host} » et RUSTY-RDC ne se comprennent pas. Le serveur est peut-être trop ancien.",
            "The server “{host}” and RUSTY-RDC do not understand each other. The server may be too old.",
        ),
    }
}

pub fn explain(kind: FailureKind) -> &'static str {
    match kind {
        FailureKind::Unknown => tr(
            "Le Bureau à distance ne trouve pas l’ordinateur « {host} ». Cela peut signifier que « {host} » \
             n’appartient pas au réseau spécifié. Vérifiez le nom de l’ordinateur et le domaine auxquels vous essayez \
             de vous connecter.",
            "Remote Desktop can’t find the computer “{host}”. This might mean that “{host}” does not belong to the \
             specified network. Verify the computer name and domain that you are trying to connect to.",
        ),
        FailureKind::Unreachable => tr(
            "Le Bureau à distance ne peut pas se connecter à l’ordinateur distant pour l’une des raisons \
             suivantes :\n\n1) L’accès à distance au serveur n’est pas activé\n2) L’ordinateur distant est hors \
             tension\n3) L’ordinateur distant n’est pas disponible sur le réseau\n\nVérifiez que l’ordinateur distant \
             est sous tension et connecté au réseau, et que l’accès à distance est activé.",
            "Remote Desktop can’t connect to the remote computer for one of these reasons:\n\n1) Remote access to the \
             server is not enabled\n2) The remote computer is turned off\n3) The remote computer is not available on \
             the network\n\nMake sure the remote computer is turned on and connected to the network, and that remote \
             access is enabled.",
        ),
        FailureKind::SignIn => tr(
            "Vos informations d’identification n’ont pas fonctionné.\n\nLes informations d’identification utilisées \
             pour la connexion à {host} n’ont pas fonctionné. Entrez de nouvelles informations d’identification.",
            "Your credentials did not work.\n\nThe credentials that were used to connect to {host} did not work. \
             Please enter new credentials.",
        ),
        FailureKind::Certificate => tr(
            "La connexion a été interrompue, car l’identité de l’ordinateur distant n’a pas pu être vérifiée.",
            "The connection has been terminated because the identity of the remote computer could not be verified.",
        ),
        FailureKind::Gateway => tr(
            "Votre ordinateur ne peut pas se connecter à l’ordinateur distant, car une erreur s’est produite avec le \
             serveur de passerelle Bureau à distance. Contactez votre administrateur réseau pour obtenir de l’aide.",
            "Your computer can’t connect to the remote computer because an error occurred with the Remote Desktop \
             Gateway server. Contact your network administrator for assistance.",
        ),
        FailureKind::ServerEnded => tr(
            "Votre session des services Bureau à distance est terminée, peut-être pour l’une des raisons \
             suivantes :\n\nL’administrateur a mis fin à la session.\nUne autre connexion à l’ordinateur distant a \
             remplacé la vôtre.\nUn problème réseau s’est produit.\n\nPour obtenir de l’aide, contactez votre \
             administrateur.",
            "Your Remote Desktop Services session ended, possibly for one of the following reasons:\n\nThe \
             administrator has ended the session.\nAnother connection to the remote computer replaced yours.\nA \
             network problem occurred.\n\nFor help, contact your administrator.",
        ),
        FailureKind::Protocol => tr(
            "En raison d’une erreur de protocole, cette session sera déconnectée. Essayez de vous reconnecter à \
             l’ordinateur distant.",
            "Because of a protocol error, this session will be disconnected. Please try connecting to the remote \
             computer again.",
        ),
    }
}
