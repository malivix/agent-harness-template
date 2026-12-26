//! The `Import` type.

use super::{ImportForm, ImportKind, NameId, RowId, Rows};

/// An import.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Import {
    /// The path as one text: `crate::a::b` in Rust, `a.b` in Python, and in Go and TypeScript the
    /// text without its quotes. The `super` of Rust and the dots of Python are in `level`.
    pub path: NameId,
    /// The names that it brings, in `FileRecord::import_names`. Empty for a whole module.
    pub names: Rows,
    /// The new name of a whole module: `import a.b as c` and `extern crate a as b`.
    pub here: Option<NameId>,
    /// The file that `#[path = "x.rs"]` gives to a `mod x;`, without its quotes.
    pub file: Option<NameId>,
    /// The item around it, in `FileRecord::items`.
    pub owner: Option<RowId>,
    /// How many folders up it starts.
    pub level: u16,
    /// What it does with the path.
    pub form: ImportForm,
    /// When it counts.
    pub kind: ImportKind,
    /// It also hands the names on: `pub use`, `export from`, `export type from`.
    pub hands_on: bool,
    /// It starts with the `::` of Rust, so its first name is a package and no module.
    pub is_global: bool,
    /// Its line.
    pub line: u32,
}
