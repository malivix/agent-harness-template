//! The `Clock` type.

use std::time::{Duration, Instant};

/// How long a run may take.
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    start: Instant,
    limit: Option<Duration>,
}

/// Longer than any run.
const LONG: Duration = Duration::from_hours(12);

impl Clock {
    /// From `start` on, for `limit` or without one.
    #[must_use]
    pub fn new(start: Instant, limit: Option<Duration>) -> Self {
        Self { start, limit }
    }

    /// True when the run may take as long as it needs.
    pub(super) fn is_open(&self) -> bool {
        self.limit.is_none()
    }

    /// When all has to stop.
    pub(super) fn end(&self) -> Instant {
        self.start + self.limit.unwrap_or(LONG)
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
        let Some(limit) = self.limit else {
            return self.end();
        };
        let point = self.start + limit * percent / 100;
        point.max(Instant::now() + self.left() / 3)
    }

    /// This clock with only `parts` of what is left.
    pub(super) fn part(&self, parts: u32) -> Self {
        let now = Instant::now();
        Self {
            start: now,
            limit: self.limit.map(|_| self.left() / parts.max(1)),
        }
    }
}
