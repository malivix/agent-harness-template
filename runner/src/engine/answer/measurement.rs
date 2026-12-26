//! The `Measurement` type.

use super::{Place, Rests, Sides};

/// One value of a value row.
#[derive(Clone, Debug, PartialEq)]
pub struct Measurement {
    /// What was measured.
    pub place: Place,
    /// The value now and at the merge bases.
    pub sides: Sides,
    /// What the value rests on.
    pub rests: Rests,
}
