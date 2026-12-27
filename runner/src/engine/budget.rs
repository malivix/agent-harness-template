//! The `Budget` type.

use std::sync::{Condvar, Mutex, PoisonError};

use super::Ticket;

/// The memory that all readers share. A few large files run at a time, and small ones fill the
/// gaps.
#[derive(Debug)]
pub struct Budget {
    bytes: u64,
    free: Mutex<u64>,
    given_back: Condvar,
}

impl Budget {
    /// This many bytes for all.
    #[must_use]
    pub fn new(bytes: u64) -> Self {
        Self {
            bytes,
            free: Mutex::new(bytes),
            given_back: Condvar::new(),
        }
    }

    /// Waits until `bytes` are free and takes them until the ticket is dropped. Who asks for more
    /// than there is gets all of it, else it would wait for ever. A thread must not hold two
    /// tickets.
    #[must_use]
    pub fn reserve(&self, bytes: u64) -> Ticket<'_> {
        let bytes = bytes.min(self.bytes);
        // A reader that panicked gave its bytes back, so the number is right.
        let free = self.free.lock().unwrap_or_else(PoisonError::into_inner);
        let mut free = self
            .given_back
            .wait_while(free, |free| *free < bytes)
            .unwrap_or_else(PoisonError::into_inner);
        *free -= bytes;
        Ticket::new(self, bytes)
    }

    pub(super) fn give_back(&self, bytes: u64) {
        *self.free.lock().unwrap_or_else(PoisonError::into_inner) += bytes;
        self.given_back.notify_all();
    }
}
