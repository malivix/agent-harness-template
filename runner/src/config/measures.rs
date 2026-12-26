//! `harness/measures.toml`: what a project changes in the catalog.

mod row_setting;
mod settings;

pub use row_setting::RowSetting;
pub use settings::MeasureSettings;

use std::path::Path;

use crate::exit::HarnessError;

/// Reads the file at `root` and at each merge base. The one of a base counts for the change, so a
/// change cannot loosen its own rules.
///
/// # Errors
///
/// For an unknown row or key, or a level above the one of the catalog.
pub fn load(_root: &Path, _bases: &[String]) -> Result<MeasureSettings, HarnessError> {
    Err(HarnessError::not_built("harness/measures.toml"))
}
