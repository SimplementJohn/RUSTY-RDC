//! Installing and removing the program, for the current user.

use gpui_kit::*;
use ui_kit::i18n::tr;
use win::install::{Installation, choose_default_program};

use crate::{
    client::{Client, answer},
    texts,
    updates::version,
};

pub fn is_installed() -> bool {
    Installation::for_user().is_ok_and(|installation| installation.is_running())
}

impl Client {
    pub(crate) fn ask_to_install(&mut self, cx: &mut Context<Self>) {
        let question = tr(
            "RUSTY-RDC va être copié dans vos programmes et ajouté au menu Démarrer, sans droits d’administrateur. Les \
             fichiers .rrdp s’ouvriront avec lui. Vous pourrez le désinstaller depuis les Paramètres de Windows.\n\n\
             Voulez-vous l’installer ?",
            "RUSTY-RDC will be copied to your programs and added to the Start menu, without administrator rights. The \
             .rrdp files will open with it. You can uninstall it from the Windows settings.\n\nDo you want to install \
             it?",
        );
        let done = answer(cx, |this: &mut Self, yes: Option<()>, cx| {
            if yes.is_some() {
                this.install(cx);
            }
        });
        dialogs::confirm(self.owner(), texts::title(), question, done, cx);
    }

    fn install(&mut self, cx: &mut Context<Self>) {
        let work = cx.background_executor().spawn(async {
            let installation = Installation::for_user()?;
            installation.install(&std::env::current_exe()?, version())?;
            Ok::<_, std::io::Error>(installation)
        });
        cx.spawn(async move |this, cx| {
            let installed = work.await;
            _ = this.update(cx, |this, cx| match installed {
                Ok(installation) => {
                    log::info!("installed");
                    this.installed(installation, cx);
                }
                Err(error) => {
                    log::error!("cannot install: {:?}", error.kind());
                    let text = texts::error("L’installation a échoué.", "The installation failed.", &error);
                    this.tell(&text, cx);
                }
            });
        })
        .detach();
    }

    fn installed(&mut self, installation: Installation, cx: &mut Context<Self>) {
        let question = tr(
            "RUSTY-RDC est installé.\n\nPour que vos fichiers .rdp s’ouvrent aussi avec lui et prennent son icône, \
             Windows demande que vous le choisissiez vous-même. Voulez-vous ouvrir cette page des Paramètres ?",
            "RUSTY-RDC is installed.\n\nFor your .rdp files to open with it too and get its icon, Windows wants you to \
             choose it yourself. Do you want to open that page of the settings?",
        );
        let done = answer(cx, move |this: &mut Self, yes: Option<()>, cx| {
            if yes.is_some() {
                choose_default_program();
            }
            // It would end them. The installed one is there for the next start.
            if this.working || !this.sessions.are_over() {
                return;
            }
            // The installed one goes on, so that the updates go to it. It must not give its start to this one.
            this.receiver = None;
            match std::process::Command::new(installation.program()).spawn() {
                Ok(_) => cx.quit(),
                Err(error) => {
                    log::error!("the installed program does not start: {:?}", error.kind());
                    this.tell(
                        tr(
                            "Lancez RUSTY-RDC depuis le menu Démarrer.",
                            "Start RUSTY-RDC from the Start menu.",
                        ),
                        cx,
                    );
                }
            }
        });
        dialogs::confirm(self.owner(), texts::title(), question, done, cx);
    }

    /// After an update.
    pub(crate) fn refresh_installation(&self, cx: &Context<Self>) {
        cx.background_executor()
            .spawn(async {
                let refreshed = Installation::for_user().and_then(|installation| {
                    if installation.is_running() {
                        installation.refresh(version())
                    } else {
                        Ok(())
                    }
                });
                if let Err(error) = refreshed {
                    log::warn!(
                        "the entry in the Windows settings is not up to date: {:?}",
                        error.kind()
                    );
                }
            })
            .detach();
    }

    pub(crate) fn ask_to_uninstall(&mut self, cx: &mut Context<Self>) {
        let question = tr(
            "Voulez-vous désinstaller RUSTY-RDC ? Vos réglages, vos fichiers de connexion et vos informations \
             d’identification enregistrées sont conservés.",
            "Do you want to uninstall RUSTY-RDC? Your settings, connection files and saved credentials are kept.",
        );
        let done = answer(cx, |this: &mut Self, yes: Option<()>, cx| {
            if yes.is_none() {
                return;
            }
            let removed = Installation::for_user().and_then(|installation| installation.uninstall());
            match removed {
                Ok(()) => this.tell(tr("RUSTY-RDC est désinstallé.", "RUSTY-RDC is uninstalled."), cx),
                Err(error) => {
                    let text = texts::error(
                        "La désinstallation n’a pas pu se terminer.",
                        "The uninstallation could not finish.",
                        &error,
                    );
                    this.tell(&text, cx);
                }
            }
        });
        dialogs::confirm(0, texts::title(), question, done, cx);
    }
}
