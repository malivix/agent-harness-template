//! The `FixtureReport` type.

use super::FixtureResult;

/// How the rows did on their planted faults.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FixtureReport {
    /// One result for each row of the units that ran.
    pub rows: Vec<FixtureResult>,
}
