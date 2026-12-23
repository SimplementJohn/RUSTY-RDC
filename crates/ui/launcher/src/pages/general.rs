use gpui_kit::*;
use ui_kit::{
    i18n::tr,
    widgets::{button, label},
};
use win::icons::Icon;

use super::{group, page, paragraph, picture};
use crate::{
    Launcher, LauncherEvent,
    layout::{place, x, y},
};

impl Launcher {
    pub(crate) fn general_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let enabled = !self.busy;
        page()
            .child(group(
                (2, 4, 250, 112),
                tr("Paramètres d’ouverture de session", "Logon settings"),
            ))
            .child(picture(13, 16, Icon::LogonSettings, window))
            .child(paragraph(
                (43, 16, 200, 8),
                tr(
                    "Entrez le nom de l’ordinateur distant.",
                    "Enter the name of the remote computer.",
                ),
            ))
            .child(place(
                (43, 33, 40, 8),
                label(tr("Or&dinateur\u{a0}:", "&Computer:"), enabled, window, cx),
            ))
            .child(place((90, 31, 145, 14), self.address.clone()))
            .child(
                div()
                    .absolute()
                    .left(x(43))
                    .top(y(51))
                    .child(self.sign_in_form(window, cx)),
            )
            .child(group(
                (2, 119, 250, 52),
                tr("Paramètres de connexion", "Connection settings"),
            ))
            .child(picture(13, 131, Icon::ConnectionFile, window))
            .child(paragraph(
                (43, 130, 196, 16),
                tr(
                    "Enregistrez les paramètres de connexion actuels dans un fichier RDP ou ouvrez une connexion \
                     enregistrée.",
                    "Save the current connection settings to an RDP file or open a saved connection.",
                ),
            ))
            .child(place(
                (43, 150, 65, 14),
                button(
                    "save",
                    tr("&Enregistrer", "&Save"),
                    false,
                    enabled,
                    Self::send(cx, || LauncherEvent::Save),
                    window,
                    cx,
                ),
            ))
            .child(place(
                (112, 150, 65, 14),
                button(
                    "save-as",
                    tr("En&registrer sous...", "Sa&ve As..."),
                    false,
                    enabled,
                    Self::send(cx, || LauncherEvent::SaveAs),
                    window,
                    cx,
                ),
            ))
            .child(place(
                (181, 150, 65, 14),
                button(
                    "open",
                    tr("Ou&vrir...", "Op&en..."),
                    false,
                    enabled,
                    Self::send(cx, || LauncherEvent::Open),
                    window,
                    cx,
                ),
            ))
    }
}
