//! The `FixtureResult` type.

use super::FixtureState;
use crate::measures::MeasureId;

/// How one row did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FixtureResult {
    /// The row.
    pub row: MeasureId,
    /// It found the planted fault with the expected value and was silent on the look-alike.
    pub value: FixtureState,
    /// Its limit was crossed by one case and just missed by another.
    pub limit: FixtureState,
}
