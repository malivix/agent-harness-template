//! The `SourceSet` type.

use std::path::PathBuf;

use super::{Change, FileId, SourceFile};
use crate::engine::answer::Gap;

/// All files of a run, on all sides, and what the change is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourceSet {
    /// The root of the checkout.
    pub root: PathBuf,
    /// Every version of every file, evidence too, sorted by path and then by side. A position in
    /// it is a [`FileId`].
    pub files: Vec<SourceFile>,
    /// What could not be listed.
    pub gaps: Vec<Gap>,
    /// The submodules that stand at each merge base with the commit that they have now, and without
    /// edits. Nobody reads them, and they hide nothing that is new. Any other one is in `gaps`.
    pub modules: Vec<Gap>,
    /// The change.
    pub change: Change,
}

impl SourceSet {
    /// A file by its number.
    #[must_use]
    pub fn file(&self, file: FileId) -> Option<&SourceFile> {
        self.files.get(file.index())
    }

    /// All files with their numbers.
    pub fn numbered(&self) -> impl Iterator<Item = (FileId, &SourceFile)> + '_ {
        (0..).map(FileId).zip(&self.files)
    }
}
