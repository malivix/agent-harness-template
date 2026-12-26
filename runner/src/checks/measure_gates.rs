//! The step `measure-gates`: the rows that the owner lets stop a change.

use super::{CheckContext, CheckOutput};
use crate::engine::Reading;
use crate::engine::answer::{Gap, Reason};
use crate::engine::facts::Change;
use crate::exit::HarnessError;

/// Judges those rows on the reading of the run, without a deadline and without the store.
///
/// # Errors
///
/// While it is not built. No project has this step before.
pub fn run(_ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    Err(HarnessError::not_built("the step `measure-gates`"))
}

/// The gaps that can alter the answer for `change`: in a changed file, or in one that a changed
/// item reaches or is reached from by imports.
///
/// # Errors
///
/// [`Reason::NotBuilt`]. All gaps count then.
pub fn relevant_gaps(_change: &Change, _reading: &Reading) -> Result<Vec<Gap>, Reason> {
    Err(Reason::NotBuilt)
}
