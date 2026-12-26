//! The `SqlStatement` type.

use std::path::Path;
use std::sync::Arc;

use super::SqlKind;
use crate::engine::answer::LineRange;

/// A statement of SQL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SqlStatement {
    /// Its path below the root.
    pub path: Arc<Path>,
    /// Its lines.
    pub lines: LineRange,
    /// What it does.
    pub kind: SqlKind,
    /// The tables that it names, in small letters, each once.
    pub tables: Vec<String>,
    /// The columns that it names, in small letters, each once.
    pub columns: Vec<String>,
    /// The statement with single spaces and without comments.
    pub text: String,
}
