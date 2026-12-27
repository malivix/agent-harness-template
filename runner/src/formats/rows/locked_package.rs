//! The `LockedPackage` type.

/// One exact package.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LockedPackage {
    /// Its name.
    pub name: String,
    /// Its version.
    pub version: String,
    /// Where it comes from. `None` for a package of the project.
    pub source: Option<String>,
    /// The packages that it needs, as positions in `LockFile::packages`. `None` when the lock file
    /// does not say: `go.sum` holds hashes and no links.
    pub needs: Option<Vec<u32>>,
    /// Its line.
    pub line: u32,
}
