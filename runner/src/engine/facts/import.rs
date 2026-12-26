//! The `Import` type.

use super::{ImportKind, NameId, Rows};

/// An import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Import {
    /// The path as one text: `crate::a::b` in Rust, `a.b` in Python, and in Go and TypeScript the
    /// text without its quotes. The `super` of Rust and the dots of Python are in `level`.
    pub path: NameId,
    /// The names that it brings, in `FileRecord::import_names`. Empty for a whole module.
    pub names: Rows,
    /// How many folders up it starts.
    pub level: u16,
    /// When it counts.
    pub kind: ImportKind,
    /// It also hands the names on: `pub use`, `export from`, `export type from`.
    pub hands_on: bool,
    /// Its line.
    pub line: u32,
}
