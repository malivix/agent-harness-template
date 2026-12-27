//! The `BaseMatch` type.

use super::Gap;

/// What the unit found at one merge base for a finding of the head.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BaseMatch {
    /// The same finding was there.
    There,
    /// It was not there, as far as the unit could see. `judge` checks that all was read.
    NotThere,
    /// It cannot be said, for example because the only partner is doubtful.
    NotKnown(Gap),
}

/// Whether the finding was there, when the base is known in full.
impl From<bool> for BaseMatch {
    fn from(is_there: bool) -> Self {
        if is_there {
            Self::There
        } else {
            Self::NotThere
        }
    }
}
