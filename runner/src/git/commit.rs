//! The `Commit` type of the `git` module, in its own file (CODE-13).

use std::path::PathBuf;

/// One commit of a branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    /// The full commit SHA.
    pub sha: String,
    /// The full SHA of each parent, first parent first. A merge has 2 or more.
    pub parents: Vec<String>,
    /// The full message, header and body.
    pub message: String,
    /// The paths the commit changed against its first parent. Empty for a merge.
    pub files: Vec<PathBuf>,
    /// For a merge of the default branch, the paths it changed by hand.
    pub updated: Option<Vec<PathBuf>>,
}
