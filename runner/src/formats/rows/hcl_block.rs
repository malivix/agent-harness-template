//! The `HclBlock` type.

use std::path::Path;
use std::sync::Arc;

use super::SettingEntry;
use crate::engine::answer::LineRange;

/// A block of a Terraform file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HclBlock {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// Its first word, such as `resource`.
    pub kind: String,
    /// The words after it.
    pub labels: Vec<String>,
    /// Its entries. A block inside puts its name before theirs.
    pub entries: Vec<SettingEntry>,
    /// Its lines.
    pub lines: LineRange,
}
