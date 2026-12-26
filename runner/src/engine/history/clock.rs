//! The `Clock` type.

use std::time::{Duration, Instant};

use super::super::Work;
use super::super::answer::Reason;

/// The time for the commits of a year. A first run takes 1 to 5 s.
const YEAR: Duration = Duration::from_secs(10);
/// Git that says nothing for so long has stopped working.
const SILENCE: Duration = Duration::from_secs(60);
/// More steps than [`Work`] lets pass between two looks at its clock.
const LOOK: u64 = (1 << 16) + 1;

/// The steps and the time that a log may take.
#[derive(Debug)]
pub(super) struct Clock<'a> {
    work: &'a Work,
    /// A commit takes Git much longer than its steps say, so the deadline of the caller is looked
    /// at for each one. These steps count for nobody.
    looks: Work,
    until: Option<Instant>,
}

impl<'a> Clock<'a> {
    /// For a change. It has no end in time, because the answer of a gate must not depend on how
    /// fast the machine is.
    pub(super) fn for_change(work: &'a Work) -> Self {
        Self {
            work,
            looks: work.part(u64::MAX),
            until: None,
        }
    }

    /// For the commits of a year.
    pub(super) fn for_year(work: &'a Work) -> Self {
        Self {
            until: Some(Instant::now() + YEAR),
            ..Self::for_change(work)
        }
    }

    /// Takes the steps of one commit.
    pub(super) fn draw(&self, steps: u64) -> Result<(), Reason> {
        self.work.draw(steps)?;
        self.looks.draw(LOOK)?;
        self.left().map(|_| ())
    }

    /// How long to wait for the next commit.
    pub(super) fn left(&self) -> Result<Duration, Reason> {
        let Some(until) = self.until else {
            return Ok(SILENCE);
        };
        match until.saturating_duration_since(Instant::now()) {
            Duration::ZERO => Err(Reason::Deadline),
            left => Ok(left),
        }
    }

    /// Why the wait for a commit ended without one.
    pub(super) fn overdue(&self) -> Reason {
        if self.until.is_some() {
            Reason::Deadline
        } else {
            Reason::Unreadable
        }
    }

    #[cfg(test)]
    pub(super) fn ending_now(work: &'a Work) -> Self {
        Self {
            until: Some(Instant::now()),
            ..Self::for_change(work)
        }
    }
}
