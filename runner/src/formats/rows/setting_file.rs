//! The `SettingFile` type.

use std::path::Path;
use std::sync::Arc;

use super::SettingEntry;

/// A file with names and values.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SettingFile {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// Its entries, in the order of the file.
    pub entries: Vec<SettingEntry>,
}
