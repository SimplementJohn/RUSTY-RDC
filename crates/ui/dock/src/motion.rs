//! A value that goes smoothly to another one.

use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug)]
pub struct Motion {
    from: f32,
    to: f32,
    since: Option<Instant>,
    lasts: Duration,
}

impl Motion {
    pub fn at_rest(value: f32) -> Self {
        Self {
            from: value,
            to: value,
            since: None,
            lasts: Duration::ZERO,
        }
    }

    /// From where it is now. A `lasts` of zero jumps.
    pub fn go(&mut self, to: f32, lasts: Duration, now: Instant) {
        if self.to != to {
            *self = Self {
                from: self.value(now),
                to,
                since: Some(now),
                lasts,
            };
        }
    }

    pub fn target(&self) -> f32 {
        self.to
    }

    pub fn value(&self, now: Instant) -> f32 {
        let Some(since) = self.since.filter(|_| self.is_moving(now)) else {
            return self.to;
        };
        let part = now.saturating_duration_since(since).as_secs_f32() / self.lasts.as_secs_f32();
        self.from + (self.to - self.from) * ease(part)
    }

    pub fn is_moving(&self, now: Instant) -> bool {
        self.since
            .is_some_and(|since| now.saturating_duration_since(since) < self.lasts)
    }
}

/// Fast at first, soft at the end.
pub fn ease(part: f32) -> f32 {
    1. - (1. - part.clamp(0., 1.)).powi(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_turns_back_from_where_it_is() {
        let start = Instant::now();
        let after = |milliseconds| start + Duration::from_millis(milliseconds);
        let lasts = Duration::from_millis(200);
        let mut motion = Motion::at_rest(0.);
        motion.go(1., lasts, start);
        let half = motion.value(after(100));
        assert!((0.5..1.).contains(&half) && motion.is_moving(after(100)));
        motion.go(0., lasts, after(100));
        assert!((motion.value(after(100)) - half).abs() < 0.001);
        assert_eq!((motion.value(after(300)), motion.is_moving(after(300))), (0., false));
        motion.go(5., Duration::ZERO, after(400));
        assert_eq!(motion.value(after(400)), 5.);
    }
}
