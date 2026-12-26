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
    /// The hash of its content, as written.
    pub checksum: Option<String>,
    /// The packages that it needs, as positions in `LockFile::packages`.
    pub needs: Vec<u32>,
    /// Its line.
    pub line: u32,
}
