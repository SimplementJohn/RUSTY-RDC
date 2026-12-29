//! The strip above the banner: one thing at a time that is worth a click.

use std::rc::Rc;

use gpui_kit::*;
use ui_kit::{
    i18n::tr,
    theme,
    widgets::{Handler, notice},
};

use crate::{Launcher, LauncherEvent, UpdateState};

pub(crate) const HEIGHT: f32 = 32.;

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Strip {
    /// The tabs show the settings of this saved server.
    Editing(SharedString),
    /// The Servers tab shows this file.
    File(SharedString),
    /// This computer worked, and is not saved.
    Offer(SharedString),
    /// The version that runs at the next start.
    Ready(SharedString),
    /// A version the user has to download.
    ToDownload(SharedString),
}

impl Launcher {
    /// The name of the saved server whose settings are in the tabs.
    pub fn set_editing(&mut self, name: Option<SharedString>, cx: &mut Context<Self>) {
        self.editing = name;
        cx.notify();
    }

    /// The servers of [`Launcher::set_servers`] are in this file. `None`: they are the saved ones.
    pub fn set_file(&mut self, name: Option<SharedString>, cx: &mut Context<Self>) {
        self.file = name;
        cx.notify();
    }

    /// Proposes to save this computer.
    pub fn set_offer(&mut self, address: Option<SharedString>, cx: &mut Context<Self>) {
        self.offer = address;
        cx.notify();
    }

    pub(crate) fn strip(&self) -> Option<Strip> {
        if let Some(name) = &self.editing {
            return Some(Strip::Editing(name.clone()));
        }
        if let Some(name) = &self.file {
            return Some(Strip::File(name.clone()));
        }
        if let Some(address) = &self.offer {
            return Some(Strip::Offer(address.clone()));
        }
        let (version, strip): (_, fn(SharedString) -> Strip) = match &self.updates.state {
            UpdateState::Ready(version) => (version, Strip::Ready),
            UpdateState::Available(version) | UpdateState::InstallFailed(version) => (version, Strip::ToDownload),
            _ => return None,
        };
        (self.postponed.as_ref() != Some(version)).then(|| strip(version.clone()))
    }

    pub(crate) fn strip_view(&self, strip: Strip, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let with = |text: &str, value: &str| text.replace("{}", value);
        let action = |caption: &'static str, handler: Handler<()>| (SharedString::from(caption), handler);
        let postpone = |version: SharedString| {
            let this = cx.entity();
            let handler: Handler<()> = Rc::new(move |(), _, cx| {
                this.update(cx, |this, cx| {
                    this.postponed = Some(version.clone());
                    cx.notify();
                });
            });
            action(tr("Plus tard", "Later"), handler)
        };
        let news = || {
            action(
                tr("Nouveautés", "What's new"),
                Self::send(cx, || LauncherEvent::OpenRelease),
            )
        };
        let (text, actions) = match strip {
            Strip::Editing(name) => (
                with(tr("Réglages de «\u{a0}{}\u{a0}»", "Settings of “{}”"), &name),
                vec![
                    action(tr("Enregistrer", "Save"), Self::send(cx, || LauncherEvent::Save)),
                    action(tr("Annuler", "Cancel"), Self::send(cx, || LauncherEvent::LeaveServer)),
                ],
            ),
            Strip::File(name) => (
                with(tr("Fichier «\u{a0}{}\u{a0}»", "File “{}”"), &name),
                vec![
                    action(
                        tr("Tout connecter", "Connect all"),
                        Self::send(cx, || LauncherEvent::ConnectFile),
                    ),
                    action(
                        tr("Fermer le fichier", "Close the file"),
                        Self::send(cx, || LauncherEvent::CloseFile),
                    ),
                ],
            ),
            Strip::Offer(address) => {
                let this = cx.entity();
                (
                    with(tr("Enregistrer {}\u{a0}?", "Save {}?"), &address),
                    vec![
                        action(
                            tr("Enregistrer...", "Save..."),
                            Self::send(cx, || LauncherEvent::KeepServer),
                        ),
                        action(
                            tr("Non merci", "No thanks"),
                            Rc::new(move |(), _, cx| this.update(cx, |this, cx| this.set_offer(None, cx))),
                        ),
                    ],
                )
            }
            Strip::Ready(version) => (
                with(tr("La version {} est prête.", "Version {} is ready."), &version),
                vec![
                    action(tr("Redémarrer", "Restart"), Self::send(cx, || LauncherEvent::Restart)),
                    news(),
                    postpone(version),
                ],
            ),
            Strip::ToDownload(version) => (
                with(
                    tr("La version {} est disponible.", "Version {} is available."),
                    &version,
                ),
                vec![
                    action(
                        tr("Télécharger...", "Download..."),
                        Self::send(cx, || LauncherEvent::OpenRelease),
                    ),
                    postpone(version),
                ],
            ),
        };
        div()
            .w_full()
            .h(theme::dp(HEIGHT))
            .child(notice(text, actions, window, cx))
            .into_any_element()
    }
}
