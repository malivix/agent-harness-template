//! What people and reviewers said about findings.

mod finding_key;
mod mark;
mod marker;
mod verdict;

pub use finding_key::FindingKey;
pub use mark::Mark;
pub use marker::Marker;
pub use verdict::Verdict;

use std::path::Path;

use crate::exit::HarnessError;

/// Adds marks to the ledger at `root`.
///
/// # Errors
///
/// When the ledger cannot be written.
pub fn add(_root: &Path, _marks: &[Mark]) -> Result<(), HarnessError> {
    Err(HarnessError::not_built("the marks in the ledger"))
}

/// All marks of the ledger at `root`, oldest first.
///
/// # Errors
///
/// When the ledger cannot be read.
pub fn read(_root: &Path) -> Result<Vec<Mark>, HarnessError> {
    Err(HarnessError::not_built("the marks in the ledger"))
}
