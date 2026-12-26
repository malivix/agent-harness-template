//! The `RowId` type.

use super::number::Number;

/// A row of another list in the same record. Which list is said where it is used. A row of
/// another file is a [`RowRef`](super::RowRef).
///
/// An `Option<RowId>` takes 4 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowId(Number);

impl RowId {
    /// The row at this position.
    #[must_use]
    pub const fn new(row: u32) -> Self {
        Self(Number::new(row))
    }

    /// The position.
    #[must_use]
    pub const fn row(self) -> u32 {
        self.0.get()
    }

    /// The position as an index.
    #[must_use]
    pub const fn index(self) -> usize {
        self.row() as usize
    }
}
