//! The `Member` type of the `members` module, in its own file (CODE-13).

use std::path::PathBuf;

/// One workspace member.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Member {
    /// The package name.
    pub name: String,
    /// The folder, relative to the root. Empty for a package at the root.
    pub dir: PathBuf,
    /// The manifest, relative to the root.
    pub manifest: PathBuf,
    /// The root file of each target (library, binaries, build script, tests, benches and
    /// examples), relative to the root, sorted and without repeats.
    pub targets: Vec<PathBuf>,
}
