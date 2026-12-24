use gpui_kit::*;
use ui_kit::{i18n::tr, theme, widgets::button};

use crate::{
    frame::{Closer, handler},
    parts,
};

pub const WIDTH: f32 = 600.;

pub struct Usage {
    closer: Closer<()>,
}

impl Usage {
    pub fn new(closer: Closer<()>) -> Self {
        Self { closer }
    }
}

const SYNTAX: &str = "rusty-rdc [<file.rdp>] [/v:<server[:port]>] [/admin] [/f] [/w:<width> /h:<height>] [/public] \
                      [/span] [/multimon] [/edit <file.rdp>] [/prompt] [/restrictedAdmin] [/remoteGuard] [/l] \
                      [/lang:<language>] [/theme:light|dark] [/style:original|rusty] [/demo]";

fn options() -> [(&'static str, &'static str); 20] {
    [
        (
            "<file.rdp>",
            tr(
                "Fichier .rdp à utiliser pour la connexion.",
                "The .rdp file to use for the connection.",
            ),
        ),
        (
            "/v:<server[:port]>",
            tr(
                "Ordinateur distant auquel se connecter.",
                "The remote computer to connect to.",
            ),
        ),
        (
            "/g:<gateway>",
            tr(
                "Non pris en charge. Choisissez la passerelle dans l’onglet Avancé ou dans un fichier .rdp.",
                "Not supported. Choose the gateway in the Advanced tab or in an .rdp file.",
            ),
        ),
        (
            "/admin",
            tr(
                "Se connecte à la session d’administration du serveur.",
                "Connects to the session for administering the server.",
            ),
        ),
        (
            "/f",
            tr(
                "Démarre le Bureau à distance en mode plein écran.",
                "Starts Remote Desktop in full-screen mode.",
            ),
        ),
        (
            "/w:<width>",
            tr(
                "Largeur de la fenêtre du Bureau à distance.",
                "The width of the Remote Desktop window.",
            ),
        ),
        (
            "/h:<height>",
            tr(
                "Hauteur de la fenêtre du Bureau à distance.",
                "The height of the Remote Desktop window.",
            ),
        ),
        (
            "/public",
            tr(
                "Exécute le Bureau à distance en mode public : aucune donnée de la session n’est enregistrée sur cet \
                 ordinateur.",
                "Runs Remote Desktop in public mode: no session data is saved on this computer.",
            ),
        ),
        (
            "/span",
            tr(
                "Identique à /multimon dans RUSTY-RDC.",
                "The same as /multimon in RUSTY-RDC.",
            ),
        ),
        (
            "/multimon",
            tr(
                "Donne au bureau distant la disposition des moniteurs de cet ordinateur.",
                "Gives the remote desktop the monitor layout of this computer.",
            ),
        ),
        (
            "/edit",
            tr(
                "Ouvre le fichier .rdp indiqué pour le modifier.",
                "Opens the given .rdp file for editing.",
            ),
        ),
        (
            "/prompt",
            tr(
                "Demande vos informations d’identification à la connexion.",
                "Prompts you for your credentials when you connect.",
            ),
        ),
        (
            "/restrictedAdmin",
            tr(
                "Se connecte sans envoyer vos informations d’identification à l’ordinateur distant, qui doit \
                 l’autoriser. Il faut en être administrateur.",
                "Connects without sending your credentials to the remote computer, which must allow it. You need to be \
                 one of its administrators.",
            ),
        ),
        (
            "/remoteGuard",
            tr(
                "Se connecte avec Remote Guard : vos informations d’identification restent sur cet ordinateur.",
                "Connects with Remote Guard: your credentials stay on this computer.",
            ),
        ),
        (
            "/l",
            tr(
                "Énumère les moniteurs de cet ordinateur et leurs identifiants.",
                "Lists the monitors of this computer and their identifiers.",
            ),
        ),
        (
            "/lang:de|en|es|fr|it|nl|pl|pt",
            tr(
                "Langue de l’interface, à la place de celle du système.",
                "Language of the interface, instead of the one of the system.",
            ),
        ),
        (
            "/theme:light|dark",
            tr(
                "Thème de l’interface, à la place de celui du système.",
                "Theme of the interface, instead of the one of the system.",
            ),
        ),
        (
            "/style:original|rusty",
            tr(
                "Style de l’interface pour ce lancement.",
                "Style of the interface for this run.",
            ),
        ),
        (
            "/demo",
            tr(
                "Montre l’interface avec des données fictives.",
                "Shows the interface with made-up data.",
            ),
        ),
        ("/?", tr("Affiche cette aide.", "Shows this help.")),
    ]
}

impl Render for Usage {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let close = handler(cx, |this: &mut Self, (), window, cx| {
            this.closer.close(Some(()), window, cx)
        });
        let ok = button("ok", "OK", true, true, close, window, cx);
        let rows = options().map(|(option, meaning)| {
            div()
                .w_full()
                .flex()
                .gap(theme::dp(8.))
                .child(div().flex_none().w(theme::dp(120.)).child(parts::paragraph(option)))
                .child(div().flex_1().min_w_0().child(parts::paragraph(meaning)))
        });
        parts::column(0.)
            .child(
                parts::message_body(12.)
                    .child(parts::paragraph(SYNTAX))
                    .child(parts::column(5.).children(rows)),
            )
            .child(parts::buttons([ok]))
    }
}
