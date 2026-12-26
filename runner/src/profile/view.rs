//! The last lines of `verify`.

use crate::exit::HarnessError;
use crate::measures::{Catalog, Judged};

/// At most eight lines: what the change made worse, from medium and strong rows only, and one
/// line with the number of weak ones.
///
/// # Errors
///
/// While it is not built.
pub fn last_lines(_results: &[Judged], _catalog: &Catalog) -> Result<Vec<String>, HarnessError> {
    Err(HarnessError::not_built("the last lines of the profile"))
}
