//! The `Commit` type of the `git` module, in its own file (CODE-13).

use std::path::PathBuf;

/// One commit of a branch.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Commit {
    /// The full commit SHA.
    pub sha: String,
    /// How many parents the commit has. A merge has 2 or more.
    pub parents: u8,
    /// The full message, header and body.
    pub message: String,
    /// The paths the commit changed against its first parent. Empty for a merge.
    pub files: Vec<PathBuf>,
}
