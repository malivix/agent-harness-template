//! The `ImportMark` type.

use super::{ImportKind, Rows};

/// An import, as the tree reader saw it. A list of paths gives one mark for each path.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportMark {
    /// The first token of the statement.
    pub token: u32,
    /// The path: names or one text, in `Tree::segments`. In Rust and Python one token for each
    /// name, without the separators. In Go and TypeScript the one token of the text.
    pub path: Rows,
    /// The names that it brings, in `Tree::import_names`. Empty for a whole module.
    pub names: Rows,
    /// How many folders up it starts: the dots of Python and the `super` of Rust. `self` and
    /// `crate` of Rust stay in the path.
    pub level: u16,
    /// When it counts.
    pub kind: ImportKind,
    /// It also hands the names on: `pub use`, `export from`, `export type from`.
    pub hands_on: bool,
}
