//! The `Dependency` type.

/// A package that another one may import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    /// Its name in an import: `foo` for `foo = { package = "bar-core" }` in `Cargo.toml`.
    pub name: String,
    /// Its own name, as [`SourcePackage::name`](super::SourcePackage) has it: `bar_core`. Most
    /// often the same.
    pub package: String,
}
