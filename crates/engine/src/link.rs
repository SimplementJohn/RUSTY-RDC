//! The way to the `ironrdp-client` of the moment, for what outlives one of them: a session may use two.

use std::sync::{Mutex, PoisonError};

use ironrdp::cliprdr::backend::{ClipboardMessage, ClipboardMessageProxy};
use ironrdp_client::rdp::{RdpInputEvent, RdpInputSender};
use tokio::sync::watch;

pub(crate) struct Link {
    client: Mutex<Option<RdpInputSender>>,
    closing: watch::Sender<bool>,
}

impl Link {
    pub(crate) fn new() -> Self {
        Self {
            client: Mutex::default(),
            closing: watch::Sender::new(false),
        }
    }

    pub(crate) fn connect(&self, client: RdpInputSender) {
        // Under the lock that `close` takes: whichever comes second closes this client.
        let mut current = self.client.lock().unwrap_or_else(PoisonError::into_inner);
        if self.is_closing() {
            client.request_close();
        }
        *current = Some(client);
    }

    /// For good: a later client is closed at once.
    pub(crate) fn close(&self) {
        let current = self.client.lock().unwrap_or_else(PoisonError::into_inner);
        self.closing.send_replace(true);
        if let Some(client) = &*current {
            client.request_close();
        }
    }

    pub(crate) fn is_closing(&self) -> bool {
        *self.closing.borrow()
    }

    pub(crate) fn closing(&self) -> watch::Receiver<bool> {
        self.closing.subscribe()
    }

    /// `false`: try again later. An event nobody can receive any more counts as sent.
    pub(crate) fn try_send(&self, event: RdpInputEvent) -> bool {
        use tokio::sync::mpsc::error::TrySendError;

        let current = self.client.lock().unwrap_or_else(PoisonError::into_inner);
        let sent = current.as_ref().map(|client| client.try_send(event));
        !matches!(sent, Some(Err(TrySendError::Full(_))))
    }
}

/// Clipboard messages have their own unbounded queue in the client: losing one would leave the channel out of step.
#[derive(Clone)]
pub(crate) struct ClipboardLink(pub(crate) std::sync::Arc<Link>);

impl std::fmt::Debug for ClipboardLink {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ClipboardLink")
    }
}

impl ClipboardMessageProxy for ClipboardLink {
    fn send_clipboard_message(&self, message: ClipboardMessage) {
        let current = self.0.client.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(client) = &*current {
            // Fails once the session is over, when the message has no use.
            let _ = client.send_clipboard(message);
        }
    }
}
