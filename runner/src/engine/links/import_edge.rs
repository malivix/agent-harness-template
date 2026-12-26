//! The `ImportEdge` type.

use super::super::facts::{FileId, ImportKind};

/// One import that leads to a file of the project. An import of several files has several edges.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ImportEdge {
    /// The file with the import.
    pub from: FileId,
    /// Its row in `FileRecord::imports`.
    pub import: u32,
    /// The file that it leads to.
    pub to: FileId,
    /// When it counts.
    pub kind: ImportKind,
    /// It also hands the names on, so whoever imports `from` can reach `to`.
    pub hands_on: bool,
}
