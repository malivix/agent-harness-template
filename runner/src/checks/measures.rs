//! The step `measures`: reads the project once and writes the profile. It only reports.

use super::{CheckContext, CheckOutput};
use crate::exit::HarnessError;

/// Runs the engine for all due rows.
///
/// # Errors
///
/// While it is not built. No project has this step before.
pub fn run(_ctx: &CheckContext<'_>) -> Result<CheckOutput, HarnessError> {
    Err(HarnessError::not_built("the step `measures`"))
}
