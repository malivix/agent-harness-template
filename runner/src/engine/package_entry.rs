//! The `PackageEntry` type.

use std::path::PathBuf;

/// A file where a package starts.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackageEntry {
    /// Below the root.
    pub path: PathBuf,
    /// What starts there.
    pub kind: EntryKind,
}

/// What starts at a [`PackageEntry`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryKind {
    /// What other packages import. In Rust the `[lib]` of a package.
    Library,
    /// A program, a test, an example or a benchmark.
    Program,
    /// The build script of a crate. It alone sees the build dependencies.
    Build,
}
