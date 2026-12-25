use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};

use tokio::sync::{mpsc, oneshot};

use crate::certificate::Trust;
use crate::connection;
use crate::devices::Clipboard;
use crate::input::Input;
use crate::link::Link;
use crate::route::Route;
use crate::stats::{Measures, Target};
use crate::worker::{self, Shared, Worker};
use crate::{Desktop, Framebuffer, Request, RequestError};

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

/// A running session. Dropping it disconnects.
pub struct Session {
    shared: Arc<Shared>,
    link: Arc<Link>,
    target: Target,
    /// Ends with the session.
    _clipboard: Option<Clipboard>,
}

impl Session {
    /// Validates the request and returns at once; the connection goes on in background threads.
    pub fn start(mut request: Request) -> Result<(Self, Events), RequestError> {
        // Fails when a provider is installed already, which is as good.
        let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();

        connection::check_supported(&request)?;
        let route = Route::new(&request)?;
        let link = Arc::new(Link::new());
        let (clipboard, clipboards) = if request.settings.clipboard {
            Clipboard::open(link.clone(), worker::MAX_CLIENTS)
                .inspect_err(|error| log::warn!("the clipboard is not redirected: {error:#}"))
                .ok()
        } else {
            None
        }
        .unzip();

        let (events, receiver) = mpsc::unbounded_channel();
        let trust = Arc::new(Trust::new(
            request.settings.authentication,
            &route,
            events.clone(),
            link.clone(),
        ));
        let config = |request: &Request| {
            let trust = trust.clone();
            connection::config(
                request,
                &route,
                clipboard.is_some(),
                Arc::new(move |der, endpoint, reason| trust.decide(der, endpoint, reason)),
            )
        };
        let first = config(&request)?;
        let reconnects = connection::reconnects(&request);
        let without_udp = if first.udp_transport_enabled() && reconnects.is_some() {
            request.udp = false;
            Some(config(&request)?)
        } else {
            None
        };
        let shared = Arc::new(Shared::default());
        let target = route.target();
        Worker {
            config: first,
            without_udp,
            reconnects,
            first_desktop: match request.desktop {
                Desktop::Single { width, height, scale } => valid(width, height, scale),
                monitors @ Desktop::Monitors(_) => monitors,
            },
            settings: request.settings,
            clipboards: clipboards.unwrap_or_default(),
            shared: shared.clone(),
            link: link.clone(),
            trust,
            events,
        }
        .spawn()?;

        let session = Self {
            shared,
            link,
            target,
            _clipboard: clipboard,
        };
        Ok((session, receiver))
    }

    pub fn framebuffer(&self) -> Arc<Mutex<Framebuffer>> {
        self.shared.framebuffer.clone()
    }

    /// Call before reading the framebuffer, so that later changes send [`Event::Frame`] again.
    pub fn take_frame_signal(&self) {
        self.shared.frame_sent.store(false, Ordering::SeqCst);
        self.shared.counters.drawn();
    }

    /// Pings the server and reads the counters of the connection, once a second, until the result is dropped.
    pub fn measure(&self) -> Measures {
        Measures::start(self.target.clone(), self.shared.counters.clone())
    }

    pub fn key(&self, scancode: u8, extended: bool, extended1: bool, pressed: bool) {
        self.shared
            .input(|input| input.key(scancode, extended, extended1, pressed));
    }

    pub fn ctrl_alt_del(&self) {
        self.shared.input(Input::ctrl_alt_del);
    }

    /// Presses these keys together. Each is `(extended, scancode)`.
    pub fn chord(&self, keys: &[(bool, u8)]) {
        self.shared.input(|input| input.chord(keys));
    }

    /// Types a text. Returns whether it was sent: never a part of it.
    pub fn text(&self, text: &str) -> bool {
        self.shared.input(|input| input.text(text))
    }

    /// Releases every key and button held, when the window loses the focus.
    pub fn release_all(&self) {
        self.shared.input(Input::release_all);
    }

    pub fn lock_keys(&self, scroll: bool, num: bool, caps: bool) {
        self.shared.input(|input| input.lock_keys(scroll, num, caps));
    }

    pub fn mouse_move(&self, x: u16, y: u16) {
        self.shared.input(|input| input.mouse_move(x, y));
    }

    pub fn mouse_button(&self, button: MouseButton, pressed: bool, x: u16, y: u16) {
        self.shared.input(|input| input.mouse_button(button, pressed, x, y));
    }

    /// Wheel units: 120 a notch, positive up or right.
    pub fn wheel(&self, units: i16, horizontal: bool, x: u16, y: u16) {
        self.shared.input(|input| input.wheel(units, horizontal, x, y));
    }

    /// Debounced here: call it on every window size change.
    pub fn resize(&self, width: u16, height: u16, scale: u32) {
        self.shared.wanted.send_replace(Some(valid(width, height, scale)));
    }

    /// The user chose other monitors. A server that cannot change its desktop is connected to again.
    pub fn set_desktop(&self, desktop: Desktop) {
        let desktop = match desktop {
            Desktop::Single { width, height, scale } => valid(width, height, scale),
            monitors @ Desktop::Monitors(_) => monitors,
        };
        self.shared.insist.store(true, Ordering::SeqCst);
        self.shared.wanted.send_replace(Some(desktop));
    }

    pub fn disconnect(&self) {
        self.link.close();
    }
}

fn valid(width: u16, height: u16, scale: u32) -> Desktop {
    let (width, height) = connection::valid_size(width.into(), height.into());
    Desktop::Single {
        width,
        height,
        scale: connection::valid_scale(scale),
    }
}

impl Drop for Session {
    /// The threads end on their own: waiting for them would freeze the interface.
    fn drop(&mut self) {
        self.link.close();
    }
}
