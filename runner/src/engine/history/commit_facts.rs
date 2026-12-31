//! The `CommitFacts` type.

use super::super::facts::ObjectId;
use super::{CommitKind, FileChange};

/// What a commit changed. It never depends on settings of the machine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommitFacts {
    /// Its ID.
    pub id: ObjectId,
    /// Its parents. The first one is the line that it was made on.
    pub parents: Vec<ObjectId>,
    /// The Unix time of its author.
    pub time: i64,
    /// The start of the SHA-256 of the author's address, after the mailmap. It tells people apart
    /// and names none.
    pub author: [u8; 8],
    /// What it does.
    pub kind: CommitKind,
    /// The commit that it takes back.
    pub reverts: Option<ObjectId>,
    /// Its files, sorted by path.
    pub files: Vec<FileChange>,
}
