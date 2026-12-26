//! The `SourcePackage` type.

use std::path::PathBuf;

use super::Dependency;
use super::facts::SourceLanguage;

/// A crate, a Go module, or a package of Python or JavaScript in the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePackage {
    /// Its language.
    pub language: SourceLanguage,
    /// Its name as an import writes it: `my_crate`, `example.com/shop`, `@shop/core`.
    pub name: String,
    /// The folder of its manifest, below the root.
    pub folder: PathBuf,
    /// The files where it starts, such as `src/lib.rs`, below the root.
    pub entries: Vec<PathBuf>,
    /// The packages that it may import.
    pub dependencies: Vec<Dependency>,
}
