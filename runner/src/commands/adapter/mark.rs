//! `harness adapter mark <file>`: writes the marks of a review into the ledger.

use crate::commands::Report;
use crate::exit::HarnessError;

/// Reads the marks in `file`, one JSON object on each line.
pub(super) fn run(_file: &str) -> Result<Report, HarnessError> {
    Err(HarnessError::not_built("the marks of a review"))
}
