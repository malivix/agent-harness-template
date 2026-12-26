//! The `PathName` type.

/// A name for paths of a package, as written.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PathName {
    /// `./client` for what others import, `#client` for the package itself. At most one `*`.
    pub name: String,
    /// The files for all conditions, in the order of the file.
    pub targets: Vec<String>,
}
