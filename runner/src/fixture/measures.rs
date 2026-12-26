//! Runs each row on its planted fault and on its look-alike.

use std::path::Path;

use super::FixtureReport;
use crate::exit::HarnessError;
use crate::measures::UnitEntry;

/// Runs the fixtures of `units`. `folder` holds one folder for each unit and in it one for each
/// row.
///
/// # Errors
///
/// When `folder` cannot be read.
pub fn run_fixtures(_units: &[UnitEntry], _folder: &Path) -> Result<FixtureReport, HarnessError> {
    Err(HarnessError::not_built("the fixture runner"))
}
