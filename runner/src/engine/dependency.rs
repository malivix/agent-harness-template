//! The `Dependency` type.

/// A package that another one may import.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    /// Its name in an import: `foo` for `foo = { package = "bar-core" }` in `Cargo.toml`.
    pub name: String,
    /// Its own name, as [`SourcePackage::name`](super::SourcePackage) has it: `bar_core`. Most
    /// often the same. `None` for a package from elsewhere, also when one here has the same name.
    pub package: Option<String>,
    /// Who may import it.
    pub kind: DependencyKind,
}

/// Which code of a package may import a dependency.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DependencyKind {
    /// All but a build script. Those for tests count here too: a name that only tests see is not
    /// there for the rest, so an import of it in other code would not compile.
    Normal,
    /// Only the build script: `[build-dependencies]` in `Cargo.toml`.
    Build,
}
