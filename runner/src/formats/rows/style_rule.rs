//! The `StyleRule` type.

use std::path::Path;
use std::sync::Arc;

use super::SettingEntry;

/// A rule of a style sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StyleRule {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// What it is for, with the conditions around it.
    pub selector: String,
    /// Its properties.
    pub entries: Vec<SettingEntry>,
    /// Its line.
    pub line: u32,
}
