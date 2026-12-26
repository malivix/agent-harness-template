//! The `Ticket` type.

use super::Budget;

/// Bytes of a [`Budget`]. Dropping it gives them back, also after a panic.
#[derive(Debug)]
pub struct Ticket<'a> {
    budget: &'a Budget,
    bytes: u64,
}

impl<'a> Ticket<'a> {
    pub(super) fn new(budget: &'a Budget, bytes: u64) -> Self {
        Self { budget, bytes }
    }

    /// How many bytes it holds.
    #[must_use]
    pub fn bytes(&self) -> u64 {
        self.bytes
    }
}

impl Drop for Ticket<'_> {
    fn drop(&mut self) {
        self.budget.give_back(self.bytes);
    }
}
