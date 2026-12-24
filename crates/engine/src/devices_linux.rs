//! Local devices handed to the session: clipboard, the home folder, the default printer.

use std::sync::Arc;

use anyhow::Context as _;
use ironrdp_client::rdp::CliprdrBackendFactory;
use ironrdp_cliprdr_native::LinuxClipboard;
use ironrdp_rdpdr_native::backend::NixRdpdrBackendFactory;
use ironrdp_rdpdr_native::printer::PrintTarget;
use rdpfile::Settings;

use crate::link::{ClipboardLink, Link};

/// The home folder in the settings, where Windows has the letters of its drives. The same as in `win::drives`.
const HOME: char = '~';

/// Text and pictures. Lives in a thread of its own.
pub(crate) struct Clipboard(LinuxClipboard);

impl Clipboard {
    pub(crate) fn open(link: Arc<Link>) -> anyhow::Result<Self> {
        let clipboard = LinuxClipboard::new(ClipboardLink(link)).context("open the clipboard")?;
        Ok(Self(clipboard))
    }

    pub(crate) fn backend(&self) -> Box<dyn CliprdrBackendFactory + Send> {
        self.0.backend_factory()
    }
}

/// `None`: nothing to redirect.
pub(crate) struct Devices {
    pub(crate) factory: NixRdpdrBackendFactory,
}

impl Devices {
    pub(crate) fn new(settings: &Settings) -> anyhow::Result<Option<Self>> {
        let home = settings.drives.all || settings.drives.letters.contains(&HOME);
        if settings.ports || settings.smart_cards {
            log::info!("ports and smart cards are not redirected on this system");
        }
        if !home && !settings.printers {
            return Ok(None);
        }
        let folder = std::env::var("HOME").context("no home folder")?;
        let mut factory = NixRdpdrBackendFactory::new(folder);
        if home {
            factory = factory.with_drive(1, "Home".into());
        }
        if settings.printers {
            factory = factory.with_printer("Linux".into(), PrintTarget::DefaultPrinter);
        }
        Ok(Some(Self { factory }))
    }

    /// The folder has the disks plugged in later, where the desktop puts them there.
    pub(crate) fn watch_drives(&self, _: Arc<Link>) -> Option<()> {
        None
    }
}
