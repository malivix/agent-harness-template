//! Writes `profile.json` and `profile.md`.

use std::path::Path;

use crate::exit::HarnessError;
use crate::measures::{Catalog, Judged};

/// Writes both files into `folder`. The Markdown file has at most 200 lines and the JSON file has
/// everything.
///
/// # Errors
///
/// When a file cannot be written.
pub fn write_profile(
    _results: &[Judged],
    _catalog: &Catalog,
    _folder: &Path,
) -> Result<(), HarnessError> {
    Err(HarnessError::not_built("the profile"))
}
