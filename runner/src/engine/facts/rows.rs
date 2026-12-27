//! The `Rows` type.

use std::ops::Range;

/// A part of another list of the same record or tree: from `start` up to, but without, `end`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Rows {
    /// The first position.
    pub start: u32,
    /// The position after the last one.
    pub end: u32,
}

impl Rows {
    /// The part of `list`. Empty when the positions do not fit, so a damaged one cannot panic.
    #[must_use]
    pub fn of<T>(self, list: &[T]) -> &[T] {
        list.get(self.start as usize..self.end as usize)
            .unwrap_or(&[])
    }

    /// The positions.
    #[must_use]
    pub fn numbers(self) -> Range<u32> {
        self.start..self.end
    }

    /// How many there are.
    #[must_use]
    pub fn len(self) -> u32 {
        self.end.saturating_sub(self.start)
    }

    /// True for none.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.len() == 0
    }
}
