//! The `FileChange` type.

use std::path::PathBuf;

use super::super::facts::ChangeStatus;

/// A file in a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileChange {
    /// What happened to it.
    pub status: ChangeStatus,
    /// Lines that were added and lines that were removed. `None` for a file that is no text, and
    /// in a partial clone.
    pub lines: Option<(u32, u32)>,
    /// Its path.
    pub path: PathBuf,
    /// The path before, when it was another one.
    pub old_path: Option<PathBuf>,
}
