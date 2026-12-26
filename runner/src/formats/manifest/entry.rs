//! The `ManifestEntry` type.

/// A file where a package starts, as the manifest names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestEntry {
    /// What starts there.
    pub kind: TargetKind,
    /// Its name, when it has an own one.
    pub name: Option<String>,
    /// The file, as written. `None` when only its name is given: Cargo then looks for it.
    pub path: Option<String>,
}

/// What starts at a [`ManifestEntry`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetKind {
    /// What other packages import.
    Library,
    /// A program.
    Program,
    /// An example.
    Example,
    /// A test.
    Test,
    /// A benchmark.
    Benchmark,
    /// The build script.
    Build,
}
