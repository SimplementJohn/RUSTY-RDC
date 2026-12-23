use std::rc::Rc;

use gpui_kit::*;
use ui_kit::{
    i18n::tr,
    icon::logo,
    theme,
    widgets::{button, checkbox, text, text_with_links},
};

use super::{group, page};
use crate::{
    Launcher, LauncherEvent, UpdateState,
    layout::{place, x, y},
};

impl Launcher {
    pub(crate) fn github_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let version = format!("{} {}", tr("Version", "Version"), self.updates.version);
        let picture = |top: i32, size: f32| div().absolute().left(x(13)).top(y(top)).child(logo(size, window));
        let picture = picture(17, 32.);
        page()
            .child(group((2, 4, 250, 64), tr("À propos", "About")))
            .child(picture)
            .child(place((43, 16, 200, 8), text("RUSTY-RDC", theme::text())))
            .child(place((43, 26, 200, 8), text(version, theme::text())))
            .child(place(
                (43, 38, 200, 24),
                text(
                    tr(
                        "Client Bureau à distance libre, écrit en Rust. Projet indépendant, sans lien avec Microsoft.",
                        "A free Remote Desktop client written in Rust. Independent project, not affiliated with \
                         Microsoft.",
                    ),
                    theme::text(),
                ),
            ))
            .child(group((2, 71, 250, 50), tr("Projet", "Project")))
            .child(place((13, 83, 230, 8), self.project_links(window, cx)))
            .child(place(
                (13, 98, 95, 14),
                button(
                    "donate",
                    "&Buy Me a Coffee",
                    false,
                    self.updates.donations,
                    Self::send(cx, || LauncherEvent::Donate),
                    window,
                    cx,
                ),
            ))
            .child(group((2, 124, 250, 65), tr("Mises à jour", "Updates")))
            .child(place(
                (13, 136, 230, 9),
                checkbox(
                    "automatic-updates",
                    tr(
                        "Installer &automatiquement les mises à jour depuis GitHub",
                        "Install updates from GitHub &automatically",
                    ),
                    self.updates.automatic,
                    true,
                    {
                        let this = cx.entity();
                        Rc::new(move |on, _, cx| {
                            this.update(cx, |_, cx| cx.emit(LauncherEvent::AutomaticUpdates(on)));
                        })
                    },
                    window,
                    cx,
                ),
            ))
            .child(place((13, 150, 230, 16), text(self.update_status(), theme::text())))
            .child(place((13, 169, 110, 14), self.update_button(window, cx)))
    }

    fn project_links(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let this = cx.entity();
        text_with_links(
            "project-links",
            tr(
                "[Code source sur GitHub]   -   [Signaler un problème]",
                "[Source code on GitHub]   -   [Report a problem]",
            ),
            Rc::new(move |link, _, cx| {
                this.update(cx, |_, cx| {
                    cx.emit(if link == 0 {
                        LauncherEvent::OpenProject
                    } else {
                        LauncherEvent::ReportProblem
                    });
                });
            }),
            window,
            cx,
        )
    }

    fn update_status(&self) -> SharedString {
        let with = |french, english, version: &SharedString| tr(french, english).replace("{}", version).into();
        match &self.updates.state {
            UpdateState::Unknown => tr(
                "Aucune recherche de mise à jour n’a encore été faite.",
                "Updates have not been checked yet.",
            )
            .into(),
            UpdateState::Checking => tr("Recherche de mises à jour...", "Checking for updates...").into(),
            UpdateState::Latest => tr("Vous avez la dernière version.", "You have the latest version.").into(),
            UpdateState::Available(version) => {
                with("La version {} est disponible.", "Version {} is available.", version)
            }
            UpdateState::Downloading(version) => with(
                "Téléchargement de la version {}...",
                "Downloading version {}...",
                version,
            ),
            UpdateState::Ready(version) => with(
                "La version {} est installée. Elle démarrera au prochain lancement.",
                "Version {} is installed. It will run at the next start.",
                version,
            ),
            UpdateState::CheckFailed => tr(
                "GitHub n’a pas pu être consulté. Vérifiez votre connexion à Internet.",
                "GitHub could not be reached. Check your Internet connection.",
            )
            .into(),
            UpdateState::InstallFailed(version) => with(
                "La version {} n’a pas pu être installée. Vous pouvez la télécharger vous-même.",
                "Version {} could not be installed. You can download it yourself.",
                version,
            ),
        }
    }

    fn update_button(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let (label, enabled, event): (_, _, fn() -> LauncherEvent) = match self.updates.state {
            UpdateState::Available(_) | UpdateState::InstallFailed(_) => {
                (tr("&Télécharger...", "&Download..."), true, || {
                    LauncherEvent::OpenRelease
                })
            }
            UpdateState::Ready(_) => (tr("&Redémarrer maintenant", "&Restart now"), true, || {
                LauncherEvent::Restart
            }),
            UpdateState::Checking | UpdateState::Downloading(_) => {
                (tr("&Rechercher maintenant", "Check &now"), false, || {
                    LauncherEvent::CheckForUpdates
                })
            }
            UpdateState::Unknown | UpdateState::Latest | UpdateState::CheckFailed => {
                (tr("&Rechercher maintenant", "Check &now"), true, || {
                    LauncherEvent::CheckForUpdates
                })
            }
        };
        button("update", label, false, enabled, Self::send(cx, event), window, cx)
    }
}
