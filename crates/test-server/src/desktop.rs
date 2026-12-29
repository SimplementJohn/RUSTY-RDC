//! The made-up desktop: a moving gradient that takes the size the client asks for.

use std::num::{NonZeroU16, NonZeroUsize};
use std::sync::PoisonError;
use std::time::Duration;

use ironrdp::displaycontrol::pdu::DisplayControlMonitorLayout;
use ironrdp::server::{
    BitmapUpdate, DesktopSize, DisplayContext, DisplayUpdate, KeyboardEvent, MouseEvent, PixelFormat, RdpServerDisplay,
    RdpServerDisplayUpdates, RdpServerInputHandler, ServerResult,
};
use tokio::sync::watch;
use tokio::time::{Interval, MissedTickBehavior, interval};

use crate::{Journal, Seen};

/// The gradient repeats after this many pixels.
const PERIOD: u16 = 256;
const BYTES_PER_PIXEL: usize = 4;

pub(crate) struct Input(pub(crate) Journal);

impl RdpServerInputHandler for Input {
    fn keyboard(&mut self, event: KeyboardEvent) {
        let (scancode, extended, pressed) = match event {
            KeyboardEvent::Pressed { code, extended, .. } => (code, extended, true),
            KeyboardEvent::Released { code, extended, .. } => (code, extended, false),
            KeyboardEvent::UnicodePressed(character) => return record(&self.0, Seen::Character(character)),
            _ => return,
        };
        record(
            &self.0,
            Seen::Key {
                scancode,
                extended,
                pressed,
            },
        );
    }

    fn mouse(&mut self, event: MouseEvent) {
        if let MouseEvent::Move { x, y } = event {
            record(&self.0, Seen::MouseMove { x, y });
        }
    }
}

fn record(journal: &Journal, seen: Seen) {
    journal.lock().unwrap_or_else(PoisonError::into_inner).push(seen);
}

pub(crate) struct Desktop {
    size: watch::Sender<(u16, u16)>,
    updates_per_second: u32,
    journal: Journal,
}

impl Desktop {
    pub(crate) fn new(size: (u16, u16), updates_per_second: u32, journal: Journal) -> Self {
        Self {
            size: watch::Sender::new(size),
            updates_per_second,
            journal,
        }
    }

    pub(crate) fn size_setter(&self) -> watch::Sender<(u16, u16)> {
        self.size.clone()
    }

    fn current_size(&self) -> DesktopSize {
        let (width, height) = *self.size.borrow();
        DesktopSize { width, height }
    }
}

#[async_trait::async_trait]
impl RdpServerDisplay for Desktop {
    async fn size(&mut self) -> DesktopSize {
        self.current_size()
    }

    /// Asked once per connection.
    async fn request_initial_size(&mut self, _client_size: DesktopSize) -> DesktopSize {
        record(&self.journal, Seen::Connected);
        self.current_size()
    }

    async fn updates(&mut self, _context: DisplayContext) -> ServerResult<Box<dyn RdpServerDisplayUpdates>> {
        let mut size = self.size.subscribe();
        let (width, height) = *size.borrow_and_update();
        Ok(Box::new(Updates {
            picture: gradient(width, height),
            shift: 0,
            // Without movement the picture is still sent once.
            timer: (self.updates_per_second > 0).then(|| {
                let mut timer = interval(Duration::from_secs(1) / self.updates_per_second);
                timer.set_missed_tick_behavior(MissedTickBehavior::Skip);
                timer
            }),
            sent: false,
            size,
        }))
    }

    /// How many the client may ask for.
    async fn monitor_count(&mut self) -> u32 {
        16
    }

    fn request_layout(&mut self, layout: DisplayControlMonitorLayout) {
        let (width, height) = layout.desktop_size();
        let (Ok(width), Ok(height)) = (u16::try_from(width), u16::try_from(height)) else {
            return;
        };
        record(&self.journal, Seen::Resize { width, height });
        self.size
            .send_if_modified(|size| std::mem::replace(size, (width, height)) != (width, height));
    }
}

struct Updates {
    picture: Option<BitmapUpdate>,
    shift: u16,
    timer: Option<Interval>,
    sent: bool,
    size: watch::Receiver<(u16, u16)>,
}

#[async_trait::async_trait]
impl RdpServerDisplayUpdates for Updates {
    /// Cancel safe: the state changes only after the wait.
    async fn next_update(&mut self) -> ServerResult<Option<DisplayUpdate>> {
        let next = async {
            match &mut self.timer {
                Some(timer) => _ = timer.tick().await,
                None if self.sent => std::future::pending().await,
                None => {}
            }
        };
        tokio::select! {
            changed = self.size.changed() => {
                if changed.is_err() {
                    return Ok(None);
                }
                let (width, height) = *self.size.borrow_and_update();
                return Ok(Some(DisplayUpdate::Resize(DesktopSize { width, height })));
            }
            () = next => {}
        }
        self.sent = true;
        self.shift = (self.shift + 3) % PERIOD;
        Ok(self.picture.as_ref().map(|picture| {
            let mut shifted = picture.clone();
            shifted.data = picture.data.slice(usize::from(self.shift) * BYTES_PER_PIXEL..);
            DisplayUpdate::Bitmap(shifted)
        }))
    }
}

/// Drawn once, one period wider than the desktop: a frame is this picture read from a moving offset.
fn gradient(width: u16, height: u16) -> Option<BitmapUpdate> {
    let columns = usize::from(width) + usize::from(PERIOD);
    let stride = columns * BYTES_PER_PIXEL;
    let mut pixels = Vec::with_capacity(stride * usize::from(height));
    for y in 0..height {
        for x in 0..columns {
            pixels.extend_from_slice(&[(x % 256) as u8, (y / 8 % 256) as u8, 0x80, 0xff]);
        }
    }
    Some(BitmapUpdate {
        x: 0,
        y: 0,
        width: NonZeroU16::new(width)?,
        height: NonZeroU16::new(height)?,
        format: PixelFormat::BgrA32,
        data: pixels.into(),
        stride: NonZeroUsize::new(stride)?,
    })
}
