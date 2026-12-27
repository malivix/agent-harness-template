//! The `CommitLines` type.

use super::super::facts::ObjectId;
use super::FileLines;

/// The changed lines of a commit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitLines {
    /// The commit.
    pub id: ObjectId,
    /// Its files, in the order of `CommitFacts::files`.
    pub files: Vec<FileLines>,
}
