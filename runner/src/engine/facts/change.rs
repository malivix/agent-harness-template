//! The `Change` type.

use super::ChangedFile;
use crate::engine::answer::Reason;
use crate::git::Commit;

/// What the branch and the edits in the checkout change. All of it is fixed once for the run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Change {
    /// The commit that is checked out. `None` before the first commit and without Git.
    pub head: Option<String>,
    /// Every best merge base, at most four, sorted. An error says why there is none, and then no
    /// row can call anything new.
    pub bases: Result<Vec<String>, Reason>,
    /// The files that differ from the first merge base, sorted by path.
    pub files: Vec<ChangedFile>,
    /// The commits of the branch, newest first.
    pub commits: Vec<Commit>,
}
