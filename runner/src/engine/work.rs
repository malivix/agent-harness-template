//! The `Work` type.

use std::cell::{Cell, RefCell};
use std::time::Instant;

use super::answer::Reason;
use super::facts::{FactGroup, FactSet};
use crate::counted;

/// The steps, the deadline and the declared facts of one unit, or of one join over files.
///
/// Every loop whose length is not fixed by the source draws from it: loops over pairs, walks of a
/// graph, searches. The first error is final, and each later call gives it again, so a unit
/// cannot go on by mistake. It uses cells and belongs to one thread.
///
/// A gate gets no deadline: its answer must not depend on how fast the machine is.
#[derive(Debug)]
pub struct Work {
    left: Cell<u64>,
    spent: Cell<u64>,
    deadline: Option<Instant>,
    /// Steps until the clock is asked again. A question costs about as much as 50 steps.
    until_clock: Cell<u64>,
    facts: FactSet,
    stopped: Cell<Option<Reason>>,
    /// Facts that could not be given, by the groups that deliver them.
    missed: RefCell<Vec<(FactSet, Reason)>>,
}

const CLOCK_STEPS: u64 = 1 << 16;

impl Work {
    /// This many steps, up to `deadline`, for rows that declare `facts`.
    #[must_use]
    pub fn new(steps: u64, deadline: Option<Instant>, facts: FactSet) -> Self {
        Self {
            left: Cell::new(steps),
            spent: Cell::new(0),
            deadline,
            until_clock: Cell::new(CLOCK_STEPS),
            facts,
            stopped: Cell::new(None),
            missed: RefCell::default(),
        }
    }

    /// Own steps with the same deadline and facts, for a join that several units share. Its result
    /// is kept, so it must not depend on what the first unit had left.
    #[must_use]
    pub fn part(&self, steps: u64) -> Self {
        Self::new(steps, self.deadline, self.facts)
    }

    /// Takes `steps`.
    ///
    /// # Errors
    ///
    /// [`Reason::WorkLimit`] when fewer are left, [`Reason::Deadline`] when the time is over, or
    /// the reason of an earlier error.
    pub fn draw(&self, steps: u64) -> Result<(), Reason> {
        counted::add(steps);
        self.debit(steps)?;
        if let Some(until) = self.until_clock.get().checked_sub(steps) {
            self.until_clock.set(until);
            return Ok(());
        }
        self.until_clock.set(CLOCK_STEPS);
        if self.deadline.is_some_and(|end| Instant::now() >= end) {
            return self.stop(Reason::Deadline);
        }
        Ok(())
    }

    /// Debit steps that the optional comparison has counted and checked
    /// already. Its timeout must not erase the results of completed rows.
    pub(crate) fn settle(&self, local: &Self) -> Result<(), Reason> {
        self.debit(local.spent())?;
        self.until_clock
            .set(self.until_clock.get().saturating_sub(local.spent()));
        if let Some(reason) = local.stopped() {
            return Err(reason);
        }
        if let Some((_, reason)) = local.missed().first() {
            return Err(*reason);
        }
        Ok(())
    }

    fn debit(&self, steps: u64) -> Result<(), Reason> {
        if let Some(reason) = self.stopped.get() {
            return Err(reason);
        }
        let Some(left) = self.left.get().checked_sub(steps) else {
            return self.stop(Reason::WorkLimit);
        };
        self.left.set(left);
        self.spent.set(self.spent.get().saturating_add(steps));
        Ok(())
    }

    /// True when the rows of the unit declare `group`.
    #[must_use]
    pub fn has(&self, group: FactGroup) -> bool {
        self.facts.has(group)
    }

    /// Checks that the rows of the unit declare `group`.
    ///
    /// # Errors
    ///
    /// [`Reason::UndeclaredFact`] when they do not, or the reason of an earlier error.
    pub fn need(&self, group: FactGroup) -> Result<(), Reason> {
        match self.stopped.get() {
            Some(reason) => Err(reason),
            None if self.facts.has(group) => Ok(()),
            None => self.stop(Reason::UndeclaredFact),
        }
    }

    /// Passes `fact` on and remembers its error for the rows that declare one of `groups`. A unit
    /// that drops the error so still cannot clear them; its other rows are not touched.
    pub(crate) fn given<T>(
        &self,
        groups: &[FactGroup],
        fact: Result<T, Reason>,
    ) -> Result<T, Reason> {
        fact.inspect_err(|&reason| {
            let entry = (FactSet::of(groups), reason);
            let mut missed = self.missed.borrow_mut();
            // A loop that asks again and again must not fill the memory.
            if !missed.contains(&entry) {
                missed.push(entry);
            }
        })
    }

    /// The error that stopped the work, or `None` while it can go on.
    #[must_use]
    pub fn stopped(&self) -> Option<Reason> {
        self.stopped.get()
    }

    /// The facts that could not be given so far.
    pub(crate) fn missed(&self) -> Vec<(FactSet, Reason)> {
        self.missed.borrow().clone()
    }

    /// The steps that are left.
    pub(crate) fn left(&self) -> u64 {
        self.left.get()
    }

    /// The steps so far.
    #[must_use]
    pub fn spent(&self) -> u64 {
        self.spent.get()
    }

    fn stop(&self, reason: Reason) -> Result<(), Reason> {
        self.stopped.set(Some(reason));
        Err(reason)
    }
}

#[cfg(test)]
mod tests;
