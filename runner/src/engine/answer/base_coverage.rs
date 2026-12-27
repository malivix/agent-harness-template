//! The `BaseCoverage` type.

use super::{Reason, SideCoverage};

/// What was read at the merge bases.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseCoverage {
    /// The row does not look at the base.
    NotNeeded,
    /// There is no base to look at, for example in a shallow clone.
    Unknown(Reason),
    /// One entry for each best merge base, in the order of `Change::bases`.
    Known(Vec<SideCoverage>),
}
