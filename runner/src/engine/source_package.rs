//! The `SourcePackage` type.

use std::path::PathBuf;

use super::facts::SourceLanguage;
use super::{Dependency, PackageEntry};

/// A crate, a Go module, or a package of Python or JavaScript in the project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SourcePackage {
    /// Its language.
    pub language: SourceLanguage,
    /// Its name as an import writes it: `my_crate`, `example.com/shop`, `@shop/core`.
    pub name: String,
    /// The folder of its manifest, below the root.
    pub folder: PathBuf,
    /// The files where it starts. For Rust these are all targets, as `cargo metadata` lists them:
    /// a file in `tests/` that is missing here is taken for a module and not for a crate.
    pub entries: Vec<PackageEntry>,
    /// The packages that it may import.
    pub dependencies: Vec<Dependency>,
}
