//! The `Dependency` type.

use super::DependencyKind;

/// A package that a manifest names.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    /// Its name.
    pub name: String,
    /// The versions that fit, as written.
    pub wanted: String,
    /// When it is needed.
    pub kind: DependencyKind,
    /// It comes from a folder and not from a registry: `path = "../bar"`, `workspace:*`, or a
    /// `[patch]` of Cargo. Any other one only has the name of a package that the project may hold.
    pub is_local: bool,
    /// Its line.
    pub line: u32,
}
