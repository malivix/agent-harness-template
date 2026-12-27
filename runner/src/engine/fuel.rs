//! The `Fuel` type.

use super::answer::Reason;
use crate::counted;

/// The steps that a reader may take for one file or one function. It grows with the size of the
/// input, so a reader that does more than linear work stops with [`Reason::OutOfFuel`]. That is
/// how linear time is proven, and it needs no clock.
///
/// Rules for who draws:
///
/// - [`Scanner`](super::Scanner) draws one step for each byte that it moves over and one for each
///   token. A lexer draws itself only for bytes that it looks at without moving, beyond the next
///   eight.
/// - [`TreeReader`](super::TreeReader) draws one step for each token, level and node. A tree
///   reader draws itself only for tokens that it looks at without moving, beyond the next eight.
/// - Whoever gets an error returns it at once. It is final for this file.
#[derive(Debug)]
pub struct Fuel {
    left: u64,
    spent: u64,
}

impl Fuel {
    /// This many steps.
    #[must_use]
    pub fn new(steps: u64) -> Self {
        Self {
            left: steps,
            spent: 0,
        }
    }

    /// For the lexer: 4 steps for each byte, and 1,000.
    #[must_use]
    pub fn for_text(bytes: usize) -> Self {
        Self::new(times(bytes, 4))
    }

    /// For the tree reader: 16 steps for each token, and 1,000.
    #[must_use]
    pub fn for_tree(tokens: usize) -> Self {
        Self::new(times(tokens, 16))
    }

    /// Takes `steps`.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`] when fewer are left, now and at each later call.
    #[inline]
    pub fn draw(&mut self, steps: u64) -> Result<(), Reason> {
        counted::add(steps);
        if let Some(left) = self.left.checked_sub(steps) {
            self.left = left;
            self.spent += steps;
            return Ok(());
        }
        self.spent += self.left;
        self.left = 0;
        Err(Reason::OutOfFuel)
    }

    /// The steps so far. Tests compare them for two sizes.
    #[must_use]
    pub fn spent(&self) -> u64 {
        self.spent
    }
}

fn times(size: usize, steps: u64) -> u64 {
    let size = u64::try_from(size).unwrap_or(u64::MAX);
    size.saturating_mul(steps).saturating_add(1_000)
}
