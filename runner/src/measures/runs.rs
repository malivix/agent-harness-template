//! The `Runs` type.

use super::PastRuns;
use crate::engine::answer::Reason;
use crate::record::StepRecord;

/// What the run knows about itself and about the runs before it.
#[derive(Clone, Debug)]
pub struct Runs {
    /// The steps of this run that have ended.
    pub steps: Vec<StepRecord>,
    /// The runs before, when a due row asks for them. An empty list would look like a past without a
    /// failure.
    pub past: Result<PastRuns, Reason>,
}
