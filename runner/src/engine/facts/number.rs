//! The `Number` type.

use std::fmt;
use std::num::NonZeroU32;

/// A position from 0 up to `u32::MAX - 1`, kept as one more. So an `Option` of it takes 4 bytes
/// and not 8, and there are millions of them in the rows of a large project.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Number(NonZeroU32);

impl Number {
    /// `u32::MAX` becomes the position before it. No list gets that long: a file has at most two
    /// million tokens, and the table of names refuses a text before.
    pub(super) const fn new(position: u32) -> Self {
        Self(NonZeroU32::MIN.saturating_add(position))
    }

    pub(super) const fn get(self) -> u32 {
        self.0.get() - 1
    }
}

impl fmt::Debug for Number {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.get().fmt(f)
    }
}
