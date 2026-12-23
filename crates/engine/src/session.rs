use std::sync::{Arc, Mutex};

use tokio::sync::{mpsc, oneshot};

use crate::{Framebuffer, Request, RequestError};

/// Awaitable from any executor.
pub type Events = mpsc::UnboundedReceiver<Event>;

/// The server's certificate, when Windows does not trust it.
#[derive(Clone, Debug)]
pub struct CertificateInfo {
    pub host: String,
    /// Common name, or the whole subject.
    pub subject: String,
    pub issuer: String,
    /// SHA-256, uppercase hexadecimal.
    pub fingerprint: String,
    pub reason: String,
    pub gateway: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CertificateReply {
    Accept,
    Reject,
}

#[derive(Clone, Debug)]
pub enum Pointer {
    Default,
    Hidden,
    /// Straight-alpha BGRA.
    Bitmap {
        width: u32,
        height: u32,
        hotspot: (u32, u32),
        bgra: Arc<Vec<u8>>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FailureKind {
    /// Name not found.
    Unknown,
    /// No answer, or refused.
    Unreachable,
    /// Wrong user name or password. The caller asks again.
    SignIn,
    /// The user or the settings rejected the certificate.
    Certificate,
    Gateway,
    /// Ended by the server: another connection, a sign-out, an administrator...
    ServerEnded,
    Protocol,
}

#[derive(Clone, Debug)]
pub struct Failure {
    pub kind: FailureKind,
    /// For the details section and the log. Never a secret.
    pub detail: String,
}

#[derive(Debug)]
pub enum Event {
    /// Asked at most once per session and certificate, only with `Authentication::Warn`. Dropping `reply` rejects.
    Certificate {
        info: CertificateInfo,
        reply: oneshot::Sender<CertificateReply>,
    },
    Connected,
    /// The framebuffer has this size now.
    Resized {
        width: u32,
        height: u32,
    },
    /// Tiles changed. Not sent again before [`Session::take_frame_signal`] is called.
    Frame,
    Pointer(Pointer),
    Reconnecting {
        attempt: u32,
        maximum: u32,
    },
    Reconnected,
    /// Round trip in milliseconds, bandwidth in kbit/s.
    Network {
        round_trip: u32,
        bandwidth: Option<u32>,
    },
    /// Last event. `None`: the user closed the session or signed out.
    Ended(Option<Failure>),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

/// A running session. Create and drop it on the UI thread: clipboard redirection owns a hidden window there.
/// Dropping it disconnects.
pub struct Session {
    _private: (),
}

impl Session {
    /// Validates the request and returns at once; the connection goes on in background threads.
    pub fn start(_request: Request) -> Result<(Self, Events), RequestError> {
        todo!()
    }

    pub fn framebuffer(&self) -> Arc<Mutex<Framebuffer>> {
        todo!()
    }

    /// Call before reading the framebuffer, so that later changes send [`Event::Frame`] again.
    pub fn take_frame_signal(&self) {
        todo!()
    }

    pub fn key(&self, _scancode: u8, _extended: bool, _extended1: bool, _pressed: bool) {
        todo!()
    }

    pub fn ctrl_alt_del(&self) {
        todo!()
    }

    /// Releases every key and button held, when the window loses the focus.
    pub fn release_all(&self) {
        todo!()
    }

    pub fn lock_keys(&self, _scroll: bool, _num: bool, _caps: bool) {
        todo!()
    }

    pub fn mouse_move(&self, _x: u16, _y: u16) {
        todo!()
    }

    pub fn mouse_button(&self, _button: MouseButton, _pressed: bool, _x: u16, _y: u16) {
        todo!()
    }

    /// Wheel units: 120 a notch, positive up or right.
    pub fn wheel(&self, _units: i16, _horizontal: bool, _x: u16, _y: u16) {
        todo!()
    }

    /// Debounced here: call it on every window size change.
    pub fn resize(&self, _width: u16, _height: u16, _scale: u32) {
        todo!()
    }

    pub fn disconnect(&self) {
        todo!()
    }
}
