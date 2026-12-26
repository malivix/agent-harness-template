//! The `DependencyKind` type.

/// When a package is needed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DependencyKind {
    /// When the program runs.
    Normal,
    /// For tests and tools.
    Development,
    /// To build.
    Build,
    /// Only with a feature or an extra.
    Optional,
}
