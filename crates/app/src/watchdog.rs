//! Writes to the log when the windows stop answering. Without it a freeze leaves no trace: the program does not end.

use std::{
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::{Duration, Instant},
};

use gpui_kit::*;

const BEAT: Duration = Duration::from_secs(1);
/// As long as Windows waits before it writes "Not responding" in the title.
const FROZEN: Duration = Duration::from_secs(5);

#[derive(Debug, PartialEq, Eq)]
enum Change {
    Frozen,
    /// After this long.
    Answers(Duration),
}

/// What the watching thread knows.
struct Watch {
    beat: u64,
    /// When it last changed.
    since: Instant,
    looked: Instant,
    told: bool,
}

impl Watch {
    fn new(now: Instant) -> Self {
        Self {
            beat: 0,
            since: now,
            looked: now,
            told: false,
        }
    }

    fn look(&mut self, beat: u64, now: Instant) -> Option<Change> {
        // This thread did not run either: the computer slept.
        if now - self.looked > FROZEN {
            self.since += now - self.looked;
        }
        self.looked = now;
        if beat != self.beat {
            self.beat = beat;
            let frozen = now - std::mem::replace(&mut self.since, now);
            return std::mem::take(&mut self.told).then_some(Change::Answers(frozen));
        }
        (now - self.since >= FROZEN && !std::mem::replace(&mut self.told, true)).then_some(Change::Frozen)
    }
}

pub fn start(cx: &mut App) {
    let beat = Arc::new(AtomicU64::new(0));
    let seen = Arc::downgrade(&beat);
    let watching = std::thread::Builder::new().name("watchdog".into()).spawn(move || {
        let mut watch = Watch::new(Instant::now());
        loop {
            std::thread::sleep(BEAT);
            // The interface is gone.
            let Some(beat) = seen.upgrade() else { return };
            match watch.look(beat.load(Ordering::Relaxed), Instant::now()) {
                Some(Change::Frozen) => log::error!("the windows do not answer since {} s", FROZEN.as_secs()),
                Some(Change::Answers(after)) => log::warn!("the windows answer again, after {} s", after.as_secs()),
                None => {}
            }
        }
    });
    if watching.is_err() {
        return;
    }
    cx.spawn(async move |cx| {
        loop {
            beat.fetch_add(1, Ordering::Relaxed);
            cx.background_executor().timer(BEAT).await;
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    // Not everything: GPUI has a `test` macro of its own.
    use super::{Change, Duration, Instant, Watch};

    #[test]
    fn a_freeze_is_told_once_with_its_end() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut watch = Watch::new(start);
        assert_eq!(watch.look(1, at(1)), None);
        for second in 2..6 {
            assert_eq!(watch.look(1, at(second)), None);
        }
        assert_eq!(watch.look(1, at(6)), Some(Change::Frozen));
        assert_eq!(watch.look(1, at(7)), None);
        assert_eq!(watch.look(2, at(8)), Some(Change::Answers(Duration::from_secs(7))));
        assert_eq!(watch.look(3, at(9)), None);
    }

    #[test]
    fn a_sleeping_computer_is_not_a_freeze() {
        let start = Instant::now();
        let at = |seconds| start + Duration::from_secs(seconds);
        let mut watch = Watch::new(start);
        assert_eq!(watch.look(1, at(1)), None);
        assert_eq!(watch.look(1, at(3600)), None);
        assert_eq!(watch.look(2, at(3601)), None);
    }
}
