//! The `Runs` type.

use crate::record::StepRecord;

/// What the run knows about itself. The records of past runs come with the first row that reads
/// them: an empty list would look like a past without a failure.
#[derive(Clone, Debug, Default)]
pub struct Runs {
    /// The steps of this run that have ended.
    pub steps: Vec<StepRecord>,
}
