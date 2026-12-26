//! The `Coverage` type.

use super::{BaseCoverage, Origin, SideCoverage};

/// What the answer of a row rests on. The engine fills it from the scope of the row. No unit
/// gets one, neither to read nor to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Coverage {
    pub(super) head: SideCoverage,
    pub(super) bases: BaseCoverage,
    pub(super) origin: Origin,
}

impl Coverage {
    /// The coverage of one row.
    #[must_use]
    pub fn new(head: SideCoverage, bases: BaseCoverage, origin: Origin) -> Self {
        Self {
            head,
            bases,
            origin,
        }
    }
}
