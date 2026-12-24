//! Installing and removing the program, for the current user.

use gpui_kit::*;
use ui_kit::i18n::tr;
use win::install::{Installation, choose_default_program, opens_rdp_files};

use crate::{
    client::{Client, answer},
    texts,
    updates::version,
};

pub fn is_installed() -> bool {
    Installation::for_user().is_ok_and(|installation| installation.is_running())
}

/// The file of this program, for updates. An error when the system takes care of them.
pub fn program() -> std::io::Result<std::path::PathBuf> {
    #[cfg(target_os = "linux")]
    return win::install::app_image().ok_or_else(|| std::io::ErrorKind::Unsupported.into());
    #[cfg(windows)]
    std::env::current_exe()
}

impl Client {
    pub(crate) fn ask_to_install(&mut self, cx: &mut Context<Self>) {
        let question = if cfg!(windows) {
            tr(
                "RUSTY-RDC va être copié dans vos programmes et ajouté au menu Démarrer, sans droits d’administrateur. Les \
                 fichiers .rrdp s’ouvriront avec lui. Vous pourrez le désinstaller depuis les Paramètres de Windows.\n\n\
                 Voulez-vous l’installer ?",
                "RUSTY-RDC will be copied to your programs and added to the Start menu, without administrator rights. The \
                 .rrdp files will open with it. You can uninstall it from the Windows settings.\n\nDo you want to install \
                 it?",
            )
        } else {
            tr(
                "RUSTY-RDC va être copié dans votre dossier personnel et ajouté au menu de vos applications, sans droits \
                 d’administrateur. Les fichiers .rrdp s’ouvriront avec lui.\n\nVoulez-vous l’installer ?",
                "RUSTY-RDC will be copied to your home folder and added to the menu of your applications, without administrator \
                 rights. The .rrdp files will open with it.\n\nDo you want to install it?",
            )
        };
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
        let question = if cfg!(windows) {
            tr(
                "RUSTY-RDC est installé.\n\nPour que vos fichiers .rdp s’ouvrent aussi avec lui et prennent son icône, \
                 Windows demande que vous le choisissiez vous-même. Voulez-vous ouvrir cette page des Paramètres ?",
                "RUSTY-RDC is installed.\n\nFor your .rdp files to open with it too and get its icon, Windows wants you to \
                 choose it yourself. Do you want to open that page of the settings?",
            )
        } else {
            tr(
                "RUSTY-RDC est installé.\n\nVoulez-vous que vos fichiers .rdp s’ouvrent aussi avec lui ?",
                "RUSTY-RDC is installed.\n\nDo you want your .rdp files to open with it too?",
            )
        };
        let done = answer(cx, move |_: &mut Self, yes: Option<()>, cx| {
            let page = yes.map(|()| choose_default_program());
            cx.spawn(async move |this, cx| {
                // The end of this program would stop it.
                if let Some(page) = page {
                    _ = page.await;
                }
                _ = this.update(cx, |this, cx| this.start_installed(&installation, cx));
            })
            .detach();
        });
        dialogs::confirm(self.owner(), texts::title(), question, done, cx);
    }

    fn start_installed(&mut self, installation: &Installation, cx: &mut Context<Self>) {
        // It would end them. The installed one is there for the next start.
        if self.working || !self.sessions.are_over() {
            return;
        }
        // The installed one goes on, so that the updates go to it. It must not give its start to this one.
        self.receiver = None;
        match std::process::Command::new(installation.program()).spawn() {
            Ok(_) => cx.quit(),
            Err(error) => {
                log::error!("the installed program does not start: {:?}", error.kind());
                let text = if cfg!(windows) {
                    tr(
                        "Lancez RUSTY-RDC depuis le menu Démarrer.",
                        "Start RUSTY-RDC from the Start menu.",
                    )
                } else {
                    tr(
                        "Lancez RUSTY-RDC depuis le menu de vos applications.",
                        "Start RUSTY-RDC from the menu of your applications.",
                    )
                };
                self.tell(text, cx);
            }
        }
    }

    /// What the button is for, before the page of Windows, which does not say it.
    pub(crate) fn ask_to_open_rdp_files(&mut self, cx: &mut Context<Self>) {
        if opens_rdp_files() {
            let text = tr(
                "Vos fichiers .rdp s’ouvrent déjà avec RUSTY-RDC : un double-clic suffit.",
                "Your .rdp files open with RUSTY-RDC already: double-click one.",
            );
            return self.tell(text, cx);
        }
        let question = if cfg!(windows) {
            tr(
                "Un double-clic sur un fichier .rdp ouvre pour l’instant un autre programme. Vous pouvez choisir \
             RUSTY-RDC à la place. Les fichiers .rrdp s’ouvrent déjà avec lui.\n\nDans la page de Windows qui \
             s’ouvre :\n1. Cliquez sur .rdp.\n2. Choisissez RUSTY-RDC, puis « Définir par défaut ».\n\nOuvrir cette \
             page ?",
                "A double-click on an .rdp file opens another program for now. You can choose RUSTY-RDC instead. The \
                 .rrdp files open with it already.\n\nIn the page of Windows that opens:\n1. Click .rdp.\n2. Choose \
             RUSTY-RDC, then “Set default”.\n\nOpen that page?",
            )
        } else {
            tr(
                "Un double-clic sur un fichier .rdp ouvre pour l’instant un autre programme. Les fichiers .rrdp s’ouvrent déjà \
                 avec RUSTY-RDC.\n\nVoulez-vous que les fichiers .rdp s’ouvrent aussi avec lui ?",
                "A double-click on an .rdp file opens another program for now. The .rrdp files open with RUSTY-RDC already.\n\nDo \
                 you want the .rdp files to open with it too?",
            )
        };
        let done = answer(cx, |_: &mut Self, yes: Option<()>, _| {
            if yes.is_some() {
                drop(choose_default_program());
            }
        });
        dialogs::confirm(self.owner(), texts::title(), question, done, cx);
    }

    /// After an update.
    pub(crate) fn refresh_installation(&self, cx: &Context<Self>) {
        Self::update_installation(Installation::refresh, cx);
    }

    /// After a change of language.
    pub(crate) fn translate_installation(&self, cx: &Context<Self>) {
        Self::update_installation(Installation::translate, cx);
    }

    fn update_installation(write: fn(&Installation, &str) -> std::io::Result<()>, cx: &Context<Self>) {
        cx.background_executor()
            .spawn(async move {
                let refreshed = Installation::for_user().and_then(|installation| {
                    if installation.is_running() {
                        write(&installation, version())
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
        #[cfg(target_os = "linux")]
        if win::install::is_packaged() {
            let text = tr(
                "Le système gère ce programme. Pour le retirer : sudo apt remove rusty-rdc",
                "This system takes care of the program. To remove it: sudo apt remove rusty-rdc",
            );
            return dialogs::message(0, texts::title(), text, Box::new(|_, _| {}), cx);
        }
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
