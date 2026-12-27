//! The `ImportGraph` type.

use super::super::facts::FileId;
use super::{ImportEdge, LoadedImport, OutsideImport, UnresolvedImport};

/// Which file imports which. Each import is in exactly one of the first three lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportGraph {
    /// Imports of files of the project, sorted.
    pub edges: Vec<ImportEdge>,
    /// Imports of packages, sorted.
    pub outside: Vec<OutsideImport>,
    /// Imports that fit nothing. A row that says "no cycle" or "not
    /// used" counts them as missing links.
    pub unresolved: Vec<UnresolvedImport>,
    /// Modules that a call loads together with its file, sorted. They stand in none of the three
    /// lists, and only a row about what happens at load asks for them.
    pub loaded: Vec<LoadedImport>,
}

impl ImportGraph {
    /// The imports of one file.
    #[must_use]
    pub fn of(&self, file: FileId) -> &[ImportEdge] {
        let start = self.edges.partition_point(|edge| edge.from < file);
        let end = self.edges.partition_point(|edge| edge.from <= file);
        &self.edges[start..end]
    }
}
