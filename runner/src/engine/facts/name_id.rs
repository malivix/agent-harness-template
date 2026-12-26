//! The `NameId` type.

use super::number::Number;

/// The number of an exact text in the [`NameTable`](crate::engine::NameTable) of the run. All
/// projects of a run share that table, so two equal names have one number on both sides.
///
/// An `Option<NameId>` takes 4 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NameId(Number);

impl NameId {
    /// The name with this number. The table gives numbers below `u32::MAX`.
    #[must_use]
    pub const fn new(number: u32) -> Self {
        Self(Number::new(number))
    }

    /// The number.
    #[must_use]
    pub const fn number(self) -> u32 {
        self.0.get()
    }

    /// The number as an index.
    #[must_use]
    pub const fn index(self) -> usize {
        self.number() as usize
    }
}
