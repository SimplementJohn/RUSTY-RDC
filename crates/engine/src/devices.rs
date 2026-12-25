//! Local devices handed to the session: clipboard, drives, printers, ports, smart cards.

use std::sync::{Arc, mpsc};

use anyhow::Context as _;
use ironrdp_client::rdp::{CliprdrBackendFactory, RdpInputEvent};
use ironrdp_cliprdr_native::WinClipboard;
use ironrdp_rdpdr_native::{
    LogicalDriveChange, LogicalDriveSelection, LogicalDriveWatcher, PortSelection, WindowsPortRedirection,
    WindowsPrinterRedirection, WindowsPrinterSelection, WindowsRdpdrBackendFactory,
};
use rdpfile::Settings;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, MSG, PostThreadMessageW, TranslateMessage, WM_QUIT,
};

use crate::connection;
use crate::link::{ClipboardLink, Link};

type Backends = Vec<Box<dyn CliprdrBackendFactory + Send>>;

/// Lives in a thread of its own. When a program here asks for what the remote computer copied, Windows makes the thread
/// of the clipboard wait for the answer, for up to 10 seconds: no window may live there.
pub(crate) struct Clipboard {
    thread: u32,
}

impl Clipboard {
    /// With `count` backends, one for each client the session may use.
    pub(crate) fn open(link: Arc<Link>, count: usize) -> anyhow::Result<(Self, Backends)> {
        let (sender, opened) = mpsc::channel();
        std::thread::Builder::new()
            .name("clipboard".into())
            .spawn(move || {
                // Dropped after the clipboard.
                let ole = Ole::initialize();
                let clipboard = ole.and_then(|ole| Ok((open_here(link)?, ole)));
                let (clipboard, _ole) = match clipboard {
                    Ok(opened) => opened,
                    Err(error) => return drop(sender.send(Err(error))),
                };
                let backends: Backends = (0..count).map(|_| clipboard.backend_factory()).collect();
                // SAFETY: plain call.
                let thread = unsafe { GetCurrentThreadId() };
                // Fails when the session does not start after all.
                if sender.send(Ok((Self { thread }, backends))).is_ok() {
                    pump();
                }
            })
            .context("start the clipboard thread")?;
        opened.recv().context("the clipboard thread stopped")?
    }
}

impl Drop for Clipboard {
    fn drop(&mut self) {
        // Not waited for: it may be in the middle of such an answer.
        // SAFETY: plain call. The thread has its message queue, since it made a window before it gave its number, and
        // only this message ends it.
        let _ = unsafe { PostThreadMessageW(self.thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
    }
}

fn open_here(link: Arc<Link>) -> anyhow::Result<WinClipboard> {
    let clipboard = WinClipboard::with_file_transfer(ClipboardLink(link), true).context("open the clipboard")?;
    // Otherwise it waits until our windows are no longer in front, and Windows tells that only to the thread of those.
    // What comes from the remote computer is never sent back: the library knows its own data.
    clipboard.set_announce_while_active(true);
    Ok(clipboard)
}

/// Until `WM_QUIT`.
fn pump() {
    let mut message = MSG::default();
    // SAFETY: `message` is ours for the whole loop. 0 is the end and -1 an error.
    unsafe {
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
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
