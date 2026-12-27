//! The `Newness` type.

use super::Gap;

/// Whether a finding came with this change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Newness {
    /// Not there at any merge base, and all that could show it was read.
    New,
    /// There at one merge base or more.
    Old,
    /// Here, but not known if new. Shown in the profile and never counted as new.
    NotKnown(Gap),
    /// The row does not look at the base, or it gives a value with its own base values.
    NotAsked,
}
