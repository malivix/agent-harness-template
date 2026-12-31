//! The `Clock` type.

use std::time::{Duration, Instant};

/// How long a run may take.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    start: Instant,
    limit: Option<Duration>,
    /// The end of the run around it.
    latest: Option<Instant>,
}

/// Longer than any run.
const LONG: Duration = Duration::from_hours(12);

impl Clock {
    /// From `start` on, for `limit` or without one.
    #[must_use]
    pub fn new(start: Instant, limit: Option<Duration>) -> Self {
        Self {
            start,
            limit,
            latest: None,
        }
    }

    /// The same, but it ends at `end` at the latest.
    #[must_use]
    pub fn until(self, end: Option<Instant>) -> Self {
        Self {
            latest: end,
            ..self
        }
    }

    /// True when the run may take as long as it needs.
    pub(super) fn is_open(&self) -> bool {
        self.limit.is_none()
    }

    /// When all has to stop.
    pub(super) fn end(&self) -> Instant {
        let end = self.start + self.limit.unwrap_or(LONG);
        self.latest.map_or(end, |latest| end.min(latest))
    }

    /// What is left.
    pub(super) fn left(&self) -> Duration {
        self.end().saturating_duration_since(Instant::now())
    }

    pub(super) fn is_over(&self) -> bool {
        self.left().is_zero()
    }

    /// The point where `percent` of the whole time are used, but at least a third of what is left
    /// from now on: a slow build must not leave nothing for the tests.
    pub(super) fn at(&self, percent: u32) -> Instant {
        if self.limit.is_none() && self.latest.is_none() {
            return self.end();
        }
        let whole = self.end().saturating_duration_since(self.start);
        let point = self.start + whole * percent / 100;
        point.max(Instant::now() + self.left() / 3)
    }

    /// This clock with only `parts` of what is left.
    pub(super) fn part(&self, parts: u32) -> Self {
        let now = Instant::now();
        Self {
            start: now,
            limit: self.limit.map(|_| self.left() / parts.max(1)),
            latest: self.latest,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_run_without_a_limit_is_open() {
        let now = Instant::now();
        let open = Clock::new(now, None);
        assert!(open.is_open() && open.part(2).is_open());
        assert!(!Clock::new(now, Some(Duration::ZERO)).is_open());
    }

    #[test]
    fn the_run_around_it_ends_it_earlier_and_never_later() {
        let now = Instant::now();
        let clock = Clock::new(now, Some(Duration::from_secs(60)));
        let at = |seconds: u64| now + Duration::from_secs(seconds);
        assert_eq!(clock.until(Some(at(5))).end(), at(5));
        assert_eq!(clock.until(Some(at(90))).end(), at(60));
        assert_eq!(clock.until(None).end(), at(60));
    }
}
