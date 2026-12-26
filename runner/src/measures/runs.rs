//! The `Runs` type.

use crate::ledger::Entry;
use crate::ledger::failed_tests::FailedTest;
use crate::record::StepRecord;

/// The steps of this run and the records of past runs.
#[derive(Clone, Debug, Default)]
pub struct Runs {
    /// The steps of this run that have ended.
    pub steps: Vec<StepRecord>,
    /// The records of the ledger, oldest first. Empty in CI, which has none.
    pub ledger: Vec<Entry>,
    /// Tests that failed in past runs.
    pub failed_tests: Vec<FailedTest>,
}
