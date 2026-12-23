//! Local devices handed to the session: clipboard, drives, printers, ports, smart cards.

use std::sync::Arc;

use anyhow::Context as _;
use ironrdp_client::rdp::{CliprdrBackendFactory, RdpInputEvent};
use ironrdp_cliprdr_native::WinClipboard;
use ironrdp_rdpdr_native::{
    LogicalDriveChange, LogicalDriveSelection, LogicalDriveWatcher, PortSelection, WindowsPortRedirection,
    WindowsPrinterRedirection, WindowsPrinterSelection, WindowsRdpdrBackendFactory,
};
use rdpfile::Settings;
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};

use crate::connection;
use crate::link::{ClipboardLink, Link};

/// Belongs to the thread that opens it, the interface's: Windows notifies a hidden window there.
pub(crate) struct Clipboard {
    // Declared first, so that it is dropped before OLE.
    clipboard: WinClipboard,
    _ole: Ole,
}

impl Clipboard {
    pub(crate) fn open(link: Arc<Link>) -> anyhow::Result<Self> {
        let ole = Ole::initialize()?;
        let clipboard = WinClipboard::with_file_transfer(ClipboardLink(link), true).context("open the clipboard")?;
        Ok(Self { clipboard, _ole: ole })
    }

    pub(crate) fn backend(&self) -> Box<dyn CliprdrBackendFactory + Send> {
        self.clipboard.backend_factory()
    }
}

/// Pasting remote files goes through OLE.
struct Ole {
    /// Tied to one thread.
    _not_send: std::marker::PhantomData<*const ()>,
}

impl Ole {
    fn initialize() -> anyhow::Result<Self> {
        // SAFETY: plain call; `Drop` balances it on this same thread, which `_not_send` guarantees.
        unsafe { OleInitialize(None) }.context("initialize OLE")?;
        Ok(Self {
            _not_send: std::marker::PhantomData,
        })
    }
}

impl Drop for Ole {
    fn drop(&mut self) {
        // SAFETY: balances the successful `OleInitialize` of `initialize`, on the same thread.
        unsafe { OleUninitialize() }
    }
}

/// `None`: nothing to redirect.
pub(crate) struct Devices {
    pub(crate) factory: WindowsRdpdrBackendFactory,
    /// The redirected letters, when drives plugged in later join them.
    dynamic: Option<LogicalDriveSelection>,
}

impl Devices {
    pub(crate) fn new(settings: &Settings) -> anyhow::Result<Option<Self>> {
        let drives = connection::drives(&settings.drives);
        if drives.is_empty() && !settings.printers && !settings.ports && !settings.smart_cards {
            return Ok(None);
        }
        let letters = LogicalDriveSelection::from_letters(drives.redirects_all(), drives.letters());
        let ports = if settings.ports {
            PortSelection::All
        } else {
            PortSelection::None
        };
        let factory = WindowsRdpdrBackendFactory::from_drives(Vec::new())?
            .with_logical_drives(letters.clone())?
            .with_dynamic_drives(drives.redirects_dynamic())
            .with_smartcard(settings.smart_cards)
            .with_port_redirection(WindowsPortRedirection {
                serial: ports.clone(),
                parallel: ports,
            })
            .with_printer_redirection(if settings.printers {
                WindowsPrinterRedirection::new(WindowsPrinterSelection::All)
            } else {
                WindowsPrinterRedirection::disabled()
            });
        Ok(Some(Self {
            factory,
            dynamic: drives.redirects_dynamic().then_some(letters),
        }))
    }

    /// Announces the drives plugged in during the session, as long as the watcher lives.
    pub(crate) fn watch_drives(&self, link: Arc<Link>) -> Option<LogicalDriveWatcher> {
        let watcher = LogicalDriveWatcher::spawn(self.dynamic.clone()?, move |change| {
            // A full queue leaves the change to the watcher's next look.
            link.try_send(match change {
                LogicalDriveChange::Arrived(drive) => RdpInputEvent::AddRdpdrDrive {
                    device_id: drive.device_id(),
                    name: drive.display_name(),
                },
                LogicalDriveChange::Removed(drive) => RdpInputEvent::RemoveRdpdrDrive {
                    device_id: drive.device_id(),
                },
            })
        });
        watcher
            .inspect_err(|error| log::warn!("drives plugged in later are not redirected: {error}"))
            .ok()
    }
}
