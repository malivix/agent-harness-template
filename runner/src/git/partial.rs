//! Recognizes a clone that does not hold all old files.

use std::path::Path;

use crate::exit::HarnessError;

/// True when the clone at `root` fetches old files only when somebody reads them. There a list of
/// changed lines would fetch each of them, one by one.
///
/// # Errors
///
/// When Git cannot be asked.
pub fn is_partial(_root: &Path) -> Result<bool, HarnessError> {
    Err(HarnessError::not_built("the test for a partial clone"))
}
