//! The values of trend rows at past commits.

use std::path::Path;

use crate::exit::HarnessError;
use crate::measures::Judged;

/// Adds one line with the values of the trend rows of `results` for `commit`. Only a run without
/// edits in the checkout calls it.
///
/// # Errors
///
/// When the ledger cannot be written.
pub fn add(_root: &Path, _commit: &str, _results: &[Judged]) -> Result<(), HarnessError> {
    Err(HarnessError::not_built("the past values in the ledger"))
}
