//! The `ManifestKind` type.

/// The form of a manifest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ManifestKind {
    /// `Cargo.toml`.
    Cargo,
    /// `go.mod`.
    GoModule,
    /// `package.json`.
    Npm,
    /// `pyproject.toml`.
    Python,
}
