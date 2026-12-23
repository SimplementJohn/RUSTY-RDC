use gpui_kit::*;
use rdpfile::Authentication;
use ui_kit::{
    i18n::tr,
    widgets::{button, checkbox, dropdown, label},
};
use win::icons::Icon;

use super::{group, page, paragraph, picture};
use crate::{Launcher, LauncherEvent, layout::place};

/// In the order of the list.
const CHOICES: [Authentication; 3] = [
    Authentication::ConnectWithoutWarning,
    Authentication::Warn,
    Authentication::DoNotConnect,
];

// The template leaves two lines for the text above the list; on one line, mstsc moves the rest up by eight units.
impl Launcher {
    pub(crate) fn advanced_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let enabled = !self.busy;
        page()
            .child(group((2, 4, 250, 83), tr("Authentification du serveur", "Server authentication")))
            .child(picture(13, 16, Icon::ServerAuth, window))
            .child(paragraph(
                (42, 15, 200, 32),
                tr(
                    "L’authentification serveur permet de vérifier que vous vous connectez bien à l’ordinateur distant \
                     voulu. L’intensité de la vérification requise pour la connexion est déterminée par la stratégie de \
                     sécurité de votre système.",
                    "Server authentication verifies that you are connecting to the intended remote computer. The \
                     strength of the verification required to connect is determined by your system security policy.",
                ),
            ))
            .child(place(
                (42, 55, 200, 16),
                label(
                    tr(
                        "En cas d’échec de l’aut&hentification du serveur\u{a0}:",
                        "If server &authentication fails:",
                    ),
                    enabled,
                    window,
                    cx,
                ),
            ))
            .child(place(
                (42, 67, 200, 13),
                dropdown(
                    "authentication",
                    vec![
                        tr("Établir la connexion et ne pas m’avertir", "Connect and don’t warn me").into(),
                        tr("M’avertir", "Warn me").into(),
                        tr("Ne pas établir la connexion", "Do not connect").into(),
                    ],
                    CHOICES.iter().position(|choice| *choice == self.settings.authentication).unwrap_or(0),
                    enabled,
                    Self::edit(cx, |settings, index: usize| settings.authentication = CHOICES[index]),
                    window,
                    cx,
                ),
            ))
            .child(group((2, 90, 250, 54), tr("Connexion depuis tout ordinateur", "Connect from anywhere")))
            .child(picture(13, 103, Icon::Gateway, window))
            .child(paragraph(
                (43, 102, 200, 18),
                tr(
                    "Configurer les paramètres de connexion via la passerelle Bureau à distance lorsque je travaille à \
                     distance.",
                    "Configure settings to connect through Remote Desktop Gateway when I am working remotely.",
                ),
            ))
            .child(place(
                (43, 123, 65, 14),
                button(
                    "gateway",
                    tr("&Paramètres...", "&Settings..."),
                    false,
                    enabled,
                    Self::send(cx, || LauncherEvent::GatewaySettings),
                    window,
                    cx,
                ),
            ))
            .child(group((2, 147, 250, 42), tr("Authentification d’utilisateur", "User authentication")))
            .child(picture(13, 160, Icon::UserAuth, window))
            .child(place(
                (43, 160, 200, 16),
                checkbox(
                    "web-account",
                    tr(
                        "Utiliser un compte web pour vous connecter à l’ordinateur distant",
                        "Use a web account to sign in to the remote computer",
                    ),
                    self.settings.web_account,
                    enabled,
                    Self::edit(cx, |settings, on| settings.web_account = on),
                    window,
                    cx,
                ),
            ))
    }
}
