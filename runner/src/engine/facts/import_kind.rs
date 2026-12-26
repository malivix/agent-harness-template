//! The `ImportKind` type.

/// When an import counts. Whether it also hands its names on is a question of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ImportKind {
    /// Whenever the file is used.
    Normal,
    /// Only for the type checker.
    TypeOnly,
    /// Only in tests.
    TestOnly,
    /// It runs when a function is called, not when the file is loaded.
    Late,
}
