//! The user name and how the connection will sign in: part of the collapsed form and of the General tab.

use std::rc::Rc;

use gpui_kit::*;
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{checkbox, label, text, text_with_links},
};

use crate::{Launcher, LauncherEvent, layout::place};

impl Launcher {
    /// In the collapsed window: read-only.
    pub(crate) fn sign_in_summary(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let username = if self.settings.username.is_empty() {
            tr("Aucun paramètre n’a été spécifié.", "None specified").into()
        } else {
            SharedString::from(self.settings.username.clone())
        };
        let caption = tr("Nom d’utilisateur\u{a0}:", "User name:");
        div()
            .relative()
            .child(place((0, 0, 40, 17), text(caption, theme::text())))
            .child(place((46, 0, 154, 8), text(username, theme::text())))
            .child(place((0, 16, 196, 24), self.sign_in_hint(window, cx)))
    }

    /// In the General tab: the user name can be typed when no sign-in is saved.
    pub(crate) fn sign_in_form(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let enabled = !self.busy;
        div()
            .relative()
            .child(place(
                (0, 2, 57, 8),
                label(tr("Nom d’utilisateur\u{a0}:", "User name:"), enabled, window, cx),
            ))
            .child(place(
                if_french((60, 0, 132, 13), (47, 0, 145, 13)),
                self.username.clone(),
            ))
            .child(place((0, 20, 196, 24), self.sign_in_hint(window, cx)))
            .child(place(
                (0, 44, 192, 9),
                checkbox(
                    "always-ask",
                    tr(
                        "&Toujours demander les informations d’identification",
                        "Always &ask for credentials",
                    ),
                    self.settings.always_ask_credentials,
                    enabled,
                    Self::edit(cx, |settings, ask| settings.always_ask_credentials = ask),
                    window,
                    cx,
                ),
            ))
    }

    fn sign_in_hint(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        if !self.environment.has_saved_sign_in {
            let hint = tr(
                "Vous devrez entrer vos informations d’identification lors de la connexion.",
                "You will be asked for credentials when you connect.",
            );
            return text(hint, theme::text()).into_any_element();
        }
        if self.settings.always_ask_credentials {
            let hint = tr(
                "Vos informations d’identification vous seront demandées lors de la connexion. Pour utiliser les \
                 informations d’identification enregistrées, désactivez la case à cocher suivante.",
                "You will be asked for credentials when you connect. To use saved credentials, clear the following \
                 check box.",
            );
            return text(hint, theme::text()).into_any_element();
        }
        let this = cx.entity();
        text_with_links(
            "saved-sign-in",
            tr(
                "Les informations d’identification enregistrées seront utilisées pour la connexion à cet ordinateur. \
                 Vous pouvez les [modifier] ou les [supprimer].",
                "Saved credentials will be used to connect to this computer. You can [edit] or [delete] these \
                 credentials.",
            ),
            Rc::new(move |link, _, cx| {
                this.update(cx, |this, cx| {
                    if !this.busy {
                        cx.emit(if link == 0 {
                            LauncherEvent::EditSignIn
                        } else {
                            LauncherEvent::DeleteSignIn
                        });
                    }
                });
            }),
            window,
            cx,
        )
    }
}

/// Some French controls are elsewhere, to leave room for longer texts.
pub fn if_french<T>(french: T, english: T) -> T {
    if ui_kit::i18n::is_french() { french } else { english }
}
