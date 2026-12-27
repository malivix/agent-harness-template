//! The `ProjectParts` type.

use std::sync::Arc;

use super::facts::{FileRecord, KeptFunction, Pair, SourceSet};
use super::{NameTable, ProjectSettings};

/// What a [`Project`](super::Project) is made of.
#[derive(Clone, Debug)]
pub struct ProjectParts {
    /// The files of all sides.
    pub sources: Arc<SourceSet>,
    /// The records of this side.
    pub records: Vec<Arc<FileRecord>>,
    /// The names of all sides.
    pub names: Arc<NameTable>,
    /// The functions kept for flow, sorted by row. Sides share the one of an unchanged file.
    pub kept: Vec<Arc<KeptFunction>>,
    /// For a merge base: its functions beside those of the head.
    pub pairs: Vec<Pair>,
    /// What the manifests of this side say about imports.
    pub settings: ProjectSettings,
}
