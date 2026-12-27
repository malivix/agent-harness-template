//! The `ImportAlias` type.

use std::path::PathBuf;

/// Another name for paths, such as `@/*` for `src/*`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ImportAlias {
    /// The folder where it holds, below the root.
    pub folder: PathBuf,
    /// The name, with at most one `*`.
    pub pattern: String,
    /// The paths below the root, each with a `*` when the name has one. The first that exists
    /// counts.
    pub targets: Vec<String>,
}
