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
    /// Its line.
    pub line: u32,
}
