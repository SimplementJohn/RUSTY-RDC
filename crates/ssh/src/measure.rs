//! How fast the connection is, while somebody looks.

use std::{
    convert::Infallible,
    io,
    pin::Pin,
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    task::{Context, Poll},
    time::Duration,
};

use russh::client::Handle;
use tokio::{
    io::{AsyncRead, AsyncWrite, ReadBuf},
    net::TcpStream,
    sync::{mpsc, watch},
    time::{Instant, sleep, timeout},
};

use crate::session::{Client, Event};

/// An answer that takes longer counts as none.
const ANSWERS_IN: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Measure {
    /// To the SSH server itself and back, in milliseconds. `None`: no answer in time.
    pub round_trip: Option<f32>,
    /// `None` the first time: a rate needs two.
    pub traffic: Option<Traffic>,
}

/// On the network, in bits a second.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Traffic {
    pub received: f64,
    pub sent: f64,
}

/// Bytes since the connection began.
#[derive(Default)]
pub(crate) struct Meter {
    received: AtomicU64,
    sent: AtomicU64,
}

impl Meter {
    fn read(&self) -> (u64, u64) {
        (self.received.load(Ordering::Relaxed), self.sent.load(Ordering::Relaxed))
    }
}

/// Counts what goes through.
pub(crate) struct Counted {
    pub stream: TcpStream,
    pub meter: Arc<Meter>,
}

impl AsyncRead for Counted {
    fn poll_read(mut self: Pin<&mut Self>, cx: &mut Context<'_>, buffer: &mut ReadBuf<'_>) -> Poll<io::Result<()>> {
        let before = buffer.filled().len();
        let read = Pin::new(&mut self.stream).poll_read(cx, buffer);
        let count = buffer.filled().len() - before;
        self.meter.received.fetch_add(count as u64, Ordering::Relaxed);
        read
    }
}

impl AsyncWrite for Counted {
    fn poll_write(mut self: Pin<&mut Self>, cx: &mut Context<'_>, bytes: &[u8]) -> Poll<io::Result<usize>> {
        let written = Pin::new(&mut self.stream).poll_write(cx, bytes);
        if let Poll::Ready(Ok(count)) = written {
            self.meter.sent.fetch_add(count as u64, Ordering::Relaxed);
        }
        written
    }

    fn poll_flush(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_flush(cx)
    }

    fn poll_shutdown(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<io::Result<()>> {
        Pin::new(&mut self.stream).poll_shutdown(cx)
    }
}

/// Never ends. Asks the server nothing while `pace` is `None`.
pub(crate) async fn measure(
    handle: &Handle<Client>,
    events: &mpsc::UnboundedSender<Event>,
    mut pace: watch::Receiver<Option<Duration>>,
    meter: &Meter,
) -> Infallible {
    let mut last: Option<(Instant, (u64, u64))> = None;
    loop {
        let every = *pace.borrow_and_update();
        let Some(every) = every else {
            last = None;
            if pace.changed().await.is_err() {
                // The session is dropped, and all of this with it.
                std::future::pending::<()>().await;
            }
            continue;
        };
        let start = Instant::now();
        let answer = timeout(ANSWERS_IN, handle.send_ping()).await;
        let round_trip = matches!(answer, Ok(Ok(()))).then(|| start.elapsed().as_secs_f32() * 1000.);
        let now = (Instant::now(), meter.read());
        let traffic = last.map(|(then, before)| {
            let seconds = (now.0 - then).as_secs_f64().max(0.001);
            let rate = |now: u64, before: u64| now.saturating_sub(before) as f64 * 8. / seconds;
            Traffic {
                received: rate(now.1.0, before.0),
                sent: rate(now.1.1, before.1),
            }
        });
        last = Some(now);
        _ = events.send(Event::Measured(Measure { round_trip, traffic }));
        tokio::select! {
            () = sleep(every.saturating_sub(start.elapsed())) => {}
            // Somebody looks closer, or no longer.
            Ok(()) = pace.changed() => {}
        }
    }
}
