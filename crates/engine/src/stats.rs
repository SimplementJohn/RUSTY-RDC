//! Measures of a running session, once a second, for who asks. Nothing is measured otherwise, and the only thing sent
//! is a ping to the computer of the session.

use std::net::{SocketAddr, ToSocketAddrs};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use tokio::sync::mpsc;

use crate::network::{Pinger, Sockets, TcpCounters, sockets_to};

const EVERY: Duration = Duration::from_secs(1);
/// Shorter than [`EVERY`]: a lost ping must not delay the next one.
const PING_TIMEOUT: Duration = Duration::from_millis(900);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    pub ping: Ping,
    /// `None` when Windows does not tell.
    pub traffic: Option<Traffic>,
    /// Whether a UDP connection runs beside TCP.
    pub udp: bool,
    pub video: Video,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Ping {
    /// In milliseconds.
    Answer(f32),
    /// No answer in time.
    Lost,
    /// Behind a gateway, or the address is not known.
    #[default]
    Unavailable,
}

/// Of the TCP connection. UDP has no counters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Traffic {
    /// Bits a second.
    pub received: f64,
    pub sent: f64,
    /// Bytes sent again since the start of the connection.
    pub retransmitted: u64,
    /// In milliseconds.
    pub round_trip: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Video {
    /// Pictures drawn a second. At most one per refresh of the screen.
    pub pictures: f32,
    /// Changed regions the server sent, a second.
    pub updates: f32,
    /// Pixels in them, a second.
    pub pixels: f64,
    /// From the first change to its drawing, in milliseconds. `None` when nothing changed.
    pub delay: Option<f32>,
}

/// What the session counts all the time: cheap enough.
#[derive(Default)]
pub(crate) struct Counters {
    updates: AtomicU32,
    pixels: AtomicU64,
    pictures: AtomicU32,
    /// Sum, in microseconds.
    delay: AtomicU64,
    announced: Mutex<Option<Instant>>,
}

impl Counters {
    pub(crate) fn updated(&self, pixels: u64) {
        self.updates.fetch_add(1, Ordering::Relaxed);
        self.pixels.fetch_add(pixels, Ordering::Relaxed);
    }

    pub(crate) fn announced(&self) {
        *self.announced.lock().unwrap_or_else(PoisonError::into_inner) = Some(Instant::now());
    }

    pub(crate) fn drawn(&self) {
        let announced = self.announced.lock().unwrap_or_else(PoisonError::into_inner).take();
        // Also drawn without a change, when the window opens.
        if let Some(announced) = announced {
            self.pictures.fetch_add(1, Ordering::Relaxed);
            self.delay
                .fetch_add(announced.elapsed().as_micros() as u64, Ordering::Relaxed);
        }
    }

    /// Since the last call.
    fn take(&self, elapsed: Duration) -> Video {
        let seconds = elapsed.as_secs_f64().max(0.001);
        let pictures = self.pictures.swap(0, Ordering::Relaxed);
        let delay = self.delay.swap(0, Ordering::Relaxed);
        Video {
            pictures: (f64::from(pictures) / seconds) as f32,
            updates: (f64::from(self.updates.swap(0, Ordering::Relaxed)) / seconds) as f32,
            pixels: self.pixels.swap(0, Ordering::Relaxed) as f64 / seconds,
            delay: (pictures > 0).then(|| delay as f32 / pictures as f32 / 1000.),
        }
    }
}

/// Where the session connects to.
#[derive(Clone, Debug)]
pub(crate) struct Target {
    pub(crate) server: (String, u16),
    /// `host` or `host:port`.
    pub(crate) gateway: Option<String>,
}

/// Dropping it stops the measures.
pub struct Measures(mpsc::UnboundedReceiver<Sample>);

impl Measures {
    pub(crate) fn start(target: Target, counters: Arc<Counters>) -> Self {
        let (sender, receiver) = mpsc::unbounded_channel();
        let started = std::thread::Builder::new()
            .name("session-stats".into())
            .spawn(move || measure(&target, &counters, &sender));
        if let Err(error) = started {
            log::warn!("no measures: {error}");
        }
        Self(receiver)
    }

    /// `None` when they cannot go on.
    pub async fn next(&mut self) -> Option<Sample> {
        self.0.recv().await
    }
}

fn measure(target: &Target, counters: &Counters, sender: &mpsc::UnboundedSender<Sample>) {
    let pinger = Pinger::new().inspect_err(|error| log::warn!("no ping: {error}")).ok();
    let mut way = Way::default();
    let mut last: Option<(Instant, TcpCounters)> = None;
    // What was counted while nobody looked is not from the last second.
    _ = counters.take(EVERY);
    let mut since = Instant::now();
    while !sender.is_closed() {
        let start = Instant::now();
        way.look(target);
        let ping = match (&pinger, way.pinged()) {
            (Some(pinger), Some(address)) => pinger
                .ping(address.ip(), PING_TIMEOUT)
                .map_or(Ping::Lost, |time| Ping::Answer(time.as_secs_f32() * 1000.)),
            _ => Ping::Unavailable,
        };
        std::thread::sleep(EVERY.saturating_sub(start.elapsed()));

        let now = Instant::now();
        let current = way.sockets.tcp.and_then(|socket| socket.tcp_counters());
        let traffic = match (last, current) {
            (Some((then, before)), Some(after)) => traffic(before, after, now - then),
            _ => None,
        };
        last = current.map(|counters| (now, counters));
        let sample = Sample {
            ping,
            traffic,
            udp: way.sockets.udp.is_some_and(|socket| socket.is_open()),
            video: counters.take(now - std::mem::replace(&mut since, now)),
        };
        if sender.send(sample).is_err() {
            return;
        }
    }
}

/// `None` after a reconnection, when the counters start again.
fn traffic(before: TcpCounters, after: TcpCounters, elapsed: Duration) -> Option<Traffic> {
    let rate = |before: u64, after: u64| Some(after.checked_sub(before)? as f64 * 8. / elapsed.as_secs_f64());
    Some(Traffic {
        received: rate(before.received, after.received)?,
        sent: rate(before.sent, after.sent)?,
        retransmitted: after.retransmitted,
        round_trip: after.round_trip.as_secs_f32() * 1000.,
    })
}

/// The addresses and our sockets to them.
#[derive(Default)]
struct Way {
    server: Vec<SocketAddr>,
    gateway: Vec<SocketAddr>,
    has_gateway: bool,
    sockets: Sockets,
    /// To look less often for what is not there.
    looks: u32,
}

impl Way {
    fn look(&mut self, target: &Target) {
        const HTTPS: u16 = 443;
        self.has_gateway = target.gateway.is_some();
        if self.server.is_empty() && self.gateway.is_empty() {
            let (host, port) = &target.server;
            self.server = resolve((host.as_str(), *port));
            self.gateway = target.gateway.as_deref().map_or_else(Vec::new, |gateway| {
                let with_port = resolve(gateway);
                if with_port.is_empty() {
                    resolve((gateway, HTTPS))
                } else {
                    with_port
                }
            });
        }
        let is_open = self.sockets.tcp.is_some_and(|socket| socket.is_open());
        self.looks += 1;
        // UDP starts a little after TCP, and may end before it.
        if !is_open || self.looks < 5 || self.looks.is_multiple_of(10) {
            self.sockets = sockets_to(&[&self.server[..], &self.gateway].concat());
        }
    }

    /// The server itself, when we are connected to it, or would be without delay.
    fn pinged(&self) -> Option<SocketAddr> {
        let connected = self.sockets.tcp.map(|socket| socket.peer());
        match connected {
            Some(peer) if self.server.contains(&peer) => Some(peer),
            None if !self.has_gateway => self.server.first().copied(),
            _ => None,
        }
    }
}

fn resolve(address: impl ToSocketAddrs) -> Vec<SocketAddr> {
    address.to_socket_addrs().map(Iterator::collect).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rates_are_bits_a_second() {
        let before = TcpCounters {
            received: 1000,
            sent: 10,
            ..TcpCounters::default()
        };
        let after = TcpCounters {
            received: 251_000,
            sent: 135,
            retransmitted: 9,
            round_trip: Duration::from_micros(1500),
        };
        let measured = traffic(before, after, Duration::from_secs(2)).unwrap();
        assert_eq!((measured.received, measured.sent), (1_000_000., 500.));
        assert_eq!((measured.retransmitted, measured.round_trip), (9, 1.5));
        // Another connection.
        assert_eq!(traffic(after, before, Duration::from_secs(1)), None);
    }

    #[test]
    fn pictures_and_their_delay_are_counted_once() {
        let counters = Counters::default();
        counters.updated(500);
        counters.updated(500);
        counters.announced();
        counters.drawn();
        // Without a change.
        counters.drawn();
        let video = counters.take(Duration::from_secs(1));
        assert_eq!((video.pictures, video.updates, video.pixels), (1., 2., 1000.));
        assert!(video.delay.unwrap() < 1000.);
        assert_eq!(counters.take(Duration::from_secs(1)), Video::default());
    }
}
