//! Counts work, so that a test can prove how it grows without a clock: a clock fails on a busy
//! machine. What reads, compares or searches once for each thing calls [`add`], also where no
//! budget is drawn. Outside of tests it does nothing.

use std::hash::{Hash, Hasher};

#[cfg(test)]
thread_local! {
    // Only this thread, because other tests run beside it.
    static STEPS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// Counts `steps` on this thread.
#[inline]
pub(crate) fn add(steps: u64) {
    #[cfg(test)]
    STEPS.set(STEPS.get().saturating_add(steps));
    #[cfg(not(test))]
    let _ = steps;
}

/// A name that counts how often it is compared: once in a set, and with each other name in a list.
#[derive(Clone, Copy, Debug, Eq)]
pub(crate) struct Compared<'a>(pub(crate) &'a str);

impl PartialEq for Compared<'_> {
    fn eq(&self, other: &Self) -> bool {
        add(1);
        self.0 == other.0
    }
}

impl Hash for Compared<'_> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
    }
}

/// Fails when four times the size takes more than six times the work. A sort takes a little more
/// than four times, and a look at each pair takes sixteen times. `run` must do all of its work on
/// this thread.
#[cfg(test)]
#[track_caller]
pub(crate) fn assert_linear(size: usize, run: impl Fn(usize)) {
    let steps = |count: usize| {
        STEPS.set(0);
        run(count);
        STEPS.replace(0)
    };
    let (small, large) = (steps(size), steps(4 * size));
    assert!(small >= size as u64, "only {small} steps were counted");
    assert!(large <= 6 * small, "{small} and {large} steps");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[should_panic(expected = "10000 and 160000 steps")]
    fn a_look_at_each_pair_is_not_linear() {
        assert_linear(100, |size| (0..size * size).for_each(|_| add(1)));
    }

    #[test]
    #[should_panic(expected = "only 0 steps")]
    fn work_that_nobody_counts_proves_nothing() {
        assert_linear(100, |_| ());
    }
}
