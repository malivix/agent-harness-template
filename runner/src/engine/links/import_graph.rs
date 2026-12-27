//! The `ImportGraph` type.

use super::super::facts::FileId;
use super::{ImportEdge, OutsideImport, UnresolvedImport};

/// Which file imports which. Each import is in exactly one of the three lists.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImportGraph {
    /// Imports of files of the project, sorted.
    pub edges: Vec<ImportEdge>,
    /// Imports of packages, sorted.
    pub outside: Vec<OutsideImport>,
    /// Imports that fit nothing. A row that says "no cycle" or "not
    /// used" counts them as missing links.
    pub unresolved: Vec<UnresolvedImport>,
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
