//! The session under the mouse while the user works in another program: the dock comes back for it, without a click.

use std::time::{Duration, Instant};

/// Between the mouse leaving the session and the dock going away.
const STAYS: Duration = Duration::from_millis(400);

/// What the mouse is on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Under {
    Session(u64),
    /// Which came for the last session.
    Dock,
    Elsewhere,
}

#[derive(Default)]
pub(crate) struct Hover {
    session: Option<u64>,
    /// Since when the mouse is elsewhere.
    left: Option<Instant>,
}

impl Hover {
    pub fn session(&self) -> Option<u64> {
        self.session
    }

    /// Returns whether it is another session than before, or none any more.
    pub fn follow(&mut self, under: Under, now: Instant) -> bool {
        let before = self.session;
        match under {
            Under::Session(id) => (self.session, self.left) = (Some(id), None),
            Under::Dock => self.left = None,
            Under::Elsewhere => {
                let left = *self.left.get_or_insert(now);
                if now.saturating_duration_since(left) >= STAYS {
                    self.session = None;
                }
            }
        }
        self.session != before
    }

    /// One of the sessions is in front: the dock is there for that one.
    pub fn stop(&mut self) -> bool {
        self.left = None;
        self.session.take().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dock_waits_a_moment_after_the_mouse_left() {
        let start = Instant::now();
        let mut hover = Hover::default();
        assert!(!hover.follow(Under::Elsewhere, start));
        assert!(!hover.follow(Under::Dock, start), "it belongs to no session");
        assert!(hover.follow(Under::Session(1), start));
        assert!(!hover.follow(Under::Session(1), start));
        assert!(!hover.follow(Under::Elsewhere, start));
        // Back in time, on the dock itself.
        assert!(!hover.follow(Under::Dock, start + STAYS));
        assert!(!hover.follow(Under::Elsewhere, start + STAYS));
        assert_eq!(hover.session(), Some(1));
        assert!(hover.follow(Under::Elsewhere, start + 2 * STAYS));
        assert_eq!(hover.session(), None);
    }

    #[test]
    fn it_goes_from_one_window_to_the_next_at_once() {
        let now = Instant::now();
        let mut hover = Hover::default();
        hover.follow(Under::Session(1), now);
        assert!(hover.follow(Under::Session(2), now));
        assert_eq!(hover.session(), Some(2));
        assert!(hover.stop() && !hover.stop());
    }
}
