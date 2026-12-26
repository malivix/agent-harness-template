//! Tests that failed in past runs.

mod failed_test;

pub use failed_test::FailedTest;

use std::path::Path;

use crate::exit::HarnessError;

/// Adds failed tests to the ledger at `root`.
///
/// # Errors
///
/// When the ledger cannot be written.
pub fn add(_root: &Path, _tests: &[FailedTest]) -> Result<(), HarnessError> {
    Err(HarnessError::not_built("the failed tests in the ledger"))
}

/// The failed tests of the last 1 MiB of the ledger at `root`, oldest first.
///
/// # Errors
///
/// When the ledger cannot be read.
pub fn read(_root: &Path) -> Result<Vec<FailedTest>, HarnessError> {
    Err(HarnessError::not_built("the failed tests in the ledger"))
}
