//! The background side of a session: runs the client and translates what it says.

use std::panic::AssertUnwindSafe;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use anyhow::Context as _;
use ironrdp::graphics::pointer::DecodedPointer;
use ironrdp::pdu::rdp::server_error_info::ErrorInfo;
use ironrdp_client::config::Config;
use ironrdp_client::output_channel::{OutputEventReceiver, output_channel};
use ironrdp_client::rdp::{
    AutoReconnectDecision, CliprdrBackendFactory, DesktopUpdate, DisplayResizeFallbackReason, RdpClient, RdpInputEvent,
    RdpOutputEvent,
};
use rdpfile::Settings;
use tokio::sync::{Notify, mpsc, watch};
use tokio::time::sleep;

use crate::certificate::Trust;
use crate::connection;
use crate::devices::Devices;
use crate::input::Input;
use crate::link::Link;
use crate::stats::Counters;
use crate::{Desktop, Event, Failure, FailureKind, Framebuffer, Pointer, Rect, failure};

/// One, a second when the user read the certificate for too long, and a last one without UDP.
pub(crate) const MAX_CLIENTS: usize = 3;

/// Events waiting for us. The library waits when it is full, so it also bounds the memory.
const OUTPUT_CAPACITY: usize = 64;

/// A connection that says nothing for this long is given up.
const SILENCE: Duration = Duration::from_secs(120);

/// A window being resized changes size many times a second.
const RESIZE_DELAY: Duration = Duration::from_millis(300);

/// Before trying again when the library's input queue is full.
const RETRY_DELAY: Duration = Duration::from_millis(5);

/// What the interface and the worker share.
#[derive(Default)]
pub(crate) struct Shared {
    pub(crate) framebuffer: Arc<Mutex<Framebuffer>>,
    /// An [`Event::Frame`] was sent and not taken yet.
    pub(crate) frame_sent: AtomicBool,
    pub(crate) counters: Arc<Counters>,
    pub(crate) wanted: watch::Sender<Option<Desktop>>,
    /// The user asked for it: also when the server has to be connected to again. Until it is handled.
    pub(crate) insist: AtomicBool,
    /// The library connected again by itself, with the desktop it was configured with.
    reconnected: Notify,
    /// The library connected again to change the desktop, and is configured with that one now.
    fell_back: AtomicBool,
    input: Mutex<Input>,
    input_ready: Notify,
    connected: watch::Sender<bool>,
    /// The server cannot change size, so asking again would only reconnect again.
    fixed_size: AtomicBool,
}

impl Shared {
    pub(crate) fn input<T>(&self, change: impl FnOnce(&mut Input) -> T) -> T {
        let result = change(&mut self.input.lock().unwrap_or_else(PoisonError::into_inner));
        self.input_ready.notify_one();
        result
    }

    fn set_connected(&self, connected: bool) {
        self.input(if connected { Input::open } else { Input::close });
        self.connected.send_replace(connected);
    }
}

pub(crate) struct Worker {
    pub(crate) config: Config,
    /// The same for after a failure that may come from UDP. `None` when it is not used, or when the user
    /// does not want to be connected again.
    pub(crate) without_udp: Option<Config>,
    pub(crate) reconnects: Option<u32>,
    /// `None` with several monitors.
    pub(crate) first_desktop: Desktop,
    pub(crate) settings: Settings,
    /// Made on the interface's thread. One for each client the session may use.
    pub(crate) clipboards: Vec<Box<dyn CliprdrBackendFactory + Send>>,
    pub(crate) shared: Arc<Shared>,
    pub(crate) link: Arc<Link>,
    pub(crate) trust: Arc<Trust>,
    pub(crate) events: mpsc::UnboundedSender<Event>,
}

impl Worker {
    pub(crate) fn spawn(self) -> anyhow::Result<()> {
        // Several threads: one waits for the user during a certificate prompt, the others go on.
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("rdp-worker")
            .enable_all()
            .build()
            .context("start the runtime")?;
        // The client's future is not `Send`, so it stays on this thread.
        std::thread::Builder::new()
            .name("rdp-session".into())
            .spawn(move || {
                let events = self.events.clone();
                // The interface always hears about the end, even when a library panics.
                let failure = std::panic::catch_unwind(AssertUnwindSafe(|| runtime.block_on(self.run())))
                    .unwrap_or_else(|_| Some(Failure::new(FailureKind::Protocol, "internal error")));
                // A name lookup cannot be interrupted: it ends alone.
                runtime.shutdown_background();
                let _ = events.send(Event::Ended(failure));
            })
            .context("start the session thread")?;
        Ok(())
    }

    async fn run(mut self) -> Option<Failure> {
        tokio::spawn(forward_input(self.shared.clone(), self.link.clone()));
        tokio::spawn(forward_desktop(
            self.shared.clone(),
            self.link.clone(),
            self.first_desktop.clone(),
        ));
        connection::clean_bitmap_cache();
        let devices = Devices::new(&self.settings).unwrap_or_else(|error| {
            log::warn!("no device is redirected: {error:#}");
            None
        });
        let _watcher = devices
            .as_ref()
            .and_then(|devices| devices.watch_drives(self.link.clone()));

        let mut outcome = self.run_client(devices.as_ref(), false).await;
        // Servers do not wait long for a client: this one left while the user was reading its certificate. The
        // answer is remembered, so the second connection does not ask again.
        let read_too_long = !outcome.connected && self.trust.accepted() && outcome.failed(FailureKind::Unreachable);
        if read_too_long && !self.link.is_closing() {
            outcome = self.run_client(devices.as_ref(), false).await;
        }
        // The session still runs on the server. Two connections that cross are where the library and the servers
        // disagree: once more, over TCP alone.
        if outcome.connected
            && outcome.failed(FailureKind::Protocol)
            && !self.link.is_closing()
            && let Some(config) = self.without_udp.take()
        {
            let detail = outcome.failure.map(|failure| failure.detail).unwrap_or_default();
            log::warn!("the session failed and goes on without UDP: {detail}");
            self.config = config;
            let _ = self.events.send(Event::Reconnecting { attempt: 1, maximum: 1 });
            outcome = self.run_client(devices.as_ref(), true).await;
        }
        outcome.failure
    }

    /// `again`: the session was there before.
    async fn run_client(&mut self, devices: Option<&Devices>, again: bool) -> Outcome {
        let (sender, receiver) = output_channel(OUTPUT_CAPACITY);
        let server_error = Arc::new(Mutex::new(None));
        let mut client = RdpClient::new(self.config.clone(), sender)
            .with_desktop_updates()
            .with_server_error_info_handler(Box::new({
                let server_error = server_error.clone();
                move |info| *server_error.lock().unwrap_or_else(PoisonError::into_inner) = Some(info)
            }));
        if let Some(maximum) = self.reconnects {
            client = client.with_auto_reconnect(maximum);
        }
        if let Some(clipboard) = self.clipboards.pop() {
            client = client.with_cliprdr_backend_factory(clipboard);
        }
        if let Some(devices) = devices {
            client = client.with_rdpdr_backend_factory(Box::new(devices.factory.clone()));
        }
        self.link.connect(client.input_sender());

        let pump = Pump {
            shared: self.shared.clone(),
            link: self.link.clone(),
            trust: self.trust.clone(),
            events: self.events.clone(),
            server_error,
            was_connected: again,
            again,
            failure: None,
        };
        let pump = tokio::spawn(pump.run(receiver));
        client.run().await;
        pump.await.unwrap_or_else(|_| Outcome {
            connected: true,
            failure: Some(Failure::new(FailureKind::Protocol, "internal error")),
        })
    }
}

struct Outcome {
    /// At least once.
    connected: bool,
    failure: Option<Failure>,
}

impl Outcome {
    fn failed(&self, kind: FailureKind) -> bool {
        self.failure.as_ref().is_some_and(|failure| failure.kind == kind)
    }
}

/// Turns the library's events into ours.
struct Pump {
    shared: Arc<Shared>,
    link: Arc<Link>,
    trust: Arc<Trust>,
    events: mpsc::UnboundedSender<Event>,
    server_error: Arc<Mutex<Option<ErrorInfo>>>,
    was_connected: bool,
    /// This client replaces another, and has not connected yet.
    again: bool,
    failure: Option<Failure>,
}

impl Pump {
    async fn run(mut self, mut receiver: OutputEventReceiver) -> Outcome {
        let mut last_sign = Instant::now();
        let mut silent = false;
        loop {
            tokio::select! {
                event = receiver.recv() => match event {
                    Some(event) => {
                        last_sign = Instant::now();
                        self.handle(event);
                    }
                    None => break,
                },
                () = sleep(Duration::from_secs(1)), if !*self.shared.connected.borrow() => {
                    if self.trust.asking() {
                        // The user takes the time they need.
                        last_sign = Instant::now();
                    } else if last_sign.elapsed() > SILENCE && !self.link.is_closing() {
                        silent = true;
                        self.link.close();
                    }
                }
            }
        }
        self.shared.set_connected(false);

        let failure = if self.trust.rejected() {
            Some(Failure::new(FailureKind::Certificate, "the certificate was rejected"))
        } else if silent {
            Some(Failure::new(
                FailureKind::Unreachable,
                "the server stopped answering during the connection",
            ))
        } else if self.link.is_closing() {
            None
        } else {
            self.failure
        };
        Outcome {
            connected: self.was_connected,
            failure,
        }
    }

    fn send(&self, event: Event) {
        // Fails when the interface is gone, and the session is closing then.
        let _ = self.events.send(event);
    }

    fn handle(&mut self, event: RdpOutputEvent) {
        match event {
            RdpOutputEvent::DesktopSize(size) => self.resize(size.width.into(), size.height.into()),
            RdpOutputEvent::DesktopUpdate(update) => self.draw(&update),
            event @ (RdpOutputEvent::Connected | RdpOutputEvent::AutoReconnected) => {
                if std::mem::take(&mut self.again) || matches!(event, RdpOutputEvent::AutoReconnected) {
                    self.shared.reconnected.notify_one();
                }
                self.shared.set_connected(true);
                let first = !std::mem::replace(&mut self.was_connected, true);
                log::info!("{}", if first { "connected" } else { "connected again" });
                self.send(if first { Event::Connected } else { Event::Reconnected });
            }
            RdpOutputEvent::AutoReconnecting {
                attempt,
                maximum_attempts,
                response,
                ..
            } => {
                self.shared.set_connected(false);
                log::warn!("the connection is lost, attempt {attempt} of {maximum_attempts}");
                self.send(Event::Reconnecting {
                    attempt,
                    maximum: maximum_attempts,
                });
                let _ = response.send(AutoReconnectDecision::Continue);
            }
            RdpOutputEvent::DisplayResizeFallback(reason) => {
                log::info!("the server cannot change size, connecting again: {reason:?}");
                self.shared.fell_back.store(true, Ordering::SeqCst);
                self.shared.set_connected(false);
                if !matches!(reason, DisplayResizeFallbackReason::ReactivationTimedOut) {
                    self.shared.fixed_size.store(true, Ordering::SeqCst);
                }
                self.send(Event::Reconnecting { attempt: 1, maximum: 1 });
            }
            RdpOutputEvent::NetworkCharacteristics {
                average_rtt_ms,
                bandwidth_kbps,
                ..
            } => self.send(Event::Network {
                round_trip: average_rtt_ms,
                bandwidth: bandwidth_kbps,
            }),
            RdpOutputEvent::PointerDefault => self.send(Event::Pointer(Pointer::Default)),
            RdpOutputEvent::PointerHidden => self.send(Event::Pointer(Pointer::Hidden)),
            RdpOutputEvent::PointerBitmap(pointer) => self.send(Event::Pointer(pointer_bitmap(&pointer))),
            RdpOutputEvent::LogonError(error) => log::warn!("the server reports a sign-in problem: {error:?}"),
            RdpOutputEvent::ConnectionFailure(error) => self.failure = Some(failure::connection(&error)),
            RdpOutputEvent::Terminated(result) => {
                let server_error = self.server_error.lock().unwrap_or_else(PoisonError::into_inner).take();
                self.failure = failure::termination(&result, server_error);
            }
            RdpOutputEvent::MonitorLayoutRejected => log::warn!("the server refuses these monitors"),
            _ => {}
        }
    }

    fn resize(&self, width: u32, height: u32) {
        let mut frame = self.shared.framebuffer.lock().unwrap_or_else(PoisonError::into_inner);
        if frame.size() != (width, height) {
            frame.resize(width, height);
            drop(frame);
            log::info!("the desktop is {width}x{height}");
            self.send(Event::Resized { width, height });
        }
    }

    fn draw(&self, update: &DesktopUpdate) {
        self.resize(update.width().get().into(), update.height().get().into());
        // Both ends of the region are part of it.
        let region = update.region();
        let rect = Rect {
            x: region.left.into(),
            y: region.top.into(),
            width: u32::from(region.right) + 1 - u32::from(region.left),
            height: u32::from(region.bottom) + 1 - u32::from(region.top),
        };
        self.shared
            .framebuffer
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .write(rect, update.buffer());
        self.shared
            .counters
            .updated(u64::from(rect.width) * u64::from(rect.height));
        if !self.shared.frame_sent.swap(true, Ordering::SeqCst) {
            self.shared.counters.announced();
            self.send(Event::Frame);
        }
    }
}

fn pointer_bitmap(pointer: &DecodedPointer) -> Pointer {
    let mut bgra = pointer.bitmap_data.clone();
    for pixel in bgra.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Pointer::Bitmap {
        width: pointer.width.into(),
        height: pointer.height.into(),
        hotspot: (pointer.hotspot_x.into(), pointer.hotspot_y.into()),
        bgra: Arc::new(bgra),
    }
}

async fn forward_input(shared: Arc<Shared>, link: Arc<Link>) {
    loop {
        shared.input_ready.notified().await;
        loop {
            let batch = shared.input.lock().unwrap_or_else(PoisonError::into_inner).next_batch();
            if batch.is_empty() {
                break;
            }
            while !link.try_send(RdpInputEvent::FastPath(batch.clone())) {
                sleep(RETRY_DELAY).await;
            }
        }
    }
}

fn desktop_size(change: &RdpInputEvent) -> Option<(u32, u32)> {
    match change {
        RdpInputEvent::Resize { width, height, .. } => Some(((*width).into(), (*height).into())),
        RdpInputEvent::MonitorLayout(layout) => Some(layout.desktop_size()),
        _ => None,
    }
}

async fn forward_desktop(shared: Arc<Shared>, link: Arc<Link>, mut asked: Desktop) {
    let mut configured = asked.clone();
    let mut wanted = shared.wanted.subscribe();
    let mut connected = shared.connected.subscribe();
    // `shared` owns both senders, so waiting on them never fails.
    loop {
        let again = tokio::select! {
            _ = wanted.changed() => false,
            () = shared.reconnected.notified() => true,
        };
        while tokio::time::timeout(RESIZE_DELAY, wanted.changed()).await.is_ok() {}
        if shared.fell_back.swap(false, Ordering::SeqCst) {
            configured = asked.clone();
        }
        if again {
            asked = configured.clone();
        }
        let _ = connected.wait_for(|connected| *connected).await;
        let insist = shared.insist.swap(false, Ordering::SeqCst);
        let Some(desktop) = wanted.borrow_and_update().clone() else {
            continue;
        };
        if desktop == asked || (shared.fixed_size.load(Ordering::SeqCst) && !insist) {
            continue;
        }
        // A server does not answer when it has that size already, and the library would connect again in the end.
        let has_it = again && {
            let frame = shared.framebuffer.lock().unwrap_or_else(PoisonError::into_inner);
            connection::layout_change(&desktop).is_ok_and(|event| desktop_size(&event) == Some(frame.size()))
        };
        if !has_it {
            ask(&link, &desktop).await;
        }
        asked = desktop;
    }
}

async fn ask(link: &Link, desktop: &Desktop) {
    loop {
        let event = match connection::layout_change(desktop) {
            Ok(event) => event,
            Err(error) => return log::warn!("cannot ask for these monitors: {error:#}"),
        };
        if link.try_send(event) {
            return;
        }
        sleep(RETRY_DELAY).await;
    }
}
