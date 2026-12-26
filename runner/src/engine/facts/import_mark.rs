//! The `ImportMark` type.

use super::{ImportForm, ImportKind, Rows};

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
    /// The token of the new name of a whole module: `import a.b as c` and `extern crate a as b`.
    /// Go and TypeScript write it as a name that is brought, see
    /// [`ImportNameMark`](super::ImportNameMark).
    pub here: Option<u32>,
    /// The text of `#[path = "x.rs"]` before a `mod x;`.
    pub file: Option<u32>,
    /// The item around it, in `Tree::items`. A function without an item gives the one around it.
    pub owner: Option<u32>,
    /// How many folders up it starts: the dots of Python and the `super` of Rust. `self` and
    /// `crate` of Rust stay in the path.
    pub level: u16,
    /// What it does with the path.
    pub form: ImportForm,
    /// When it counts.
    pub kind: ImportKind,
    /// It also hands the names on: `pub use`, `export from`, `export type from`.
    pub hands_on: bool,
    /// It starts with the `::` of Rust, so its first name is a package and no module.
    pub is_global: bool,
}

impl ImportMark {
    /// An import of a whole module by its path, at the top of the file. A reader changes what is
    /// different.
    #[must_use]
    pub fn new(token: u32, path: Rows, kind: ImportKind) -> Self {
        Self {
            token,
            path,
            names: Rows::default(),
            here: None,
            file: None,
            owner: None,
            level: 0,
            form: ImportForm::Path,
            kind,
            hands_on: false,
            is_global: false,
        }
    }
}
