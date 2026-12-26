//! The `Joined` type.

use std::sync::{Mutex, OnceLock, PoisonError};

use super::answer::Reason;

/// A fact over all files that is computed when the first unit asks for it, and then shared.
#[derive(Debug)]
pub(crate) struct Joined<T> {
    done: OnceLock<Result<T, Reason>>,
    /// One thread computes, and the others wait for it.
    turn: Mutex<()>,
}

impl<T> Default for Joined<T> {
    fn default() -> Self {
        Self {
            done: OnceLock::new(),
            turn: Mutex::new(()),
        }
    }
}

impl<T> Joined<T> {
    /// The fact. `make` runs at most once, unless the time ran out: a gate has no deadline and
    /// must not get the answer of a report that ran out of time.
    pub(crate) fn get(&self, make: impl FnOnce() -> Result<T, Reason>) -> Result<&T, Reason> {
        if let Some(done) = self.done.get() {
            return done.as_ref().map_err(|reason| *reason);
        }
        // A thread that panicked left nothing behind.
        let turn = self.turn.lock().unwrap_or_else(PoisonError::into_inner);
        let made = match self.done.get() {
            Some(done) => done,
            None => match make() {
                Err(Reason::Deadline) => return Err(Reason::Deadline),
                made => self.done.get_or_init(|| made),
            },
        };
        drop(turn);
        made.as_ref().map_err(|reason| *reason)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    #[test]
    fn it_is_made_once_for_all_threads() {
        let (joined, made) = (Joined::default(), AtomicU32::new(0));
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let make = || Ok(made.fetch_add(1, Ordering::SeqCst));
                    assert_eq!(joined.get(make), Ok(&0));
                });
            }
        });
        assert_eq!(made.into_inner(), 1);
    }

    #[test]
    fn an_error_stays_but_a_deadline_does_not() {
        let joined: Joined<u8> = Joined::default();
        assert_eq!(joined.get(|| Err(Reason::Deadline)), Err(Reason::Deadline));
        assert_eq!(
            joined.get(|| Err(Reason::WorkLimit)),
            Err(Reason::WorkLimit)
        );
        assert_eq!(joined.get(|| Ok(1)), Err(Reason::WorkLimit));
    }
}
