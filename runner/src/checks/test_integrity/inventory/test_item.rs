//! The `TestItem` type of the `inventory` module, in its own file (CODE-13).

use std::path::PathBuf;

use super::ItemKind;

/// One test function or test helper.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TestItem {
    /// The Cargo package that supplied the file. Empty for a standalone syntax scan.
    pub package: String,
    /// The file, relative to the root.
    pub path: PathBuf,
    /// The inline module path and the function name, as in `tests::adds`.
    pub name: String,
    /// The 1-based line of the function name.
    pub line: Option<u32>,
    /// A hash of the body's tokens.
    pub body_hash: u64,
    /// What each assertion macro call in the body compares, without its failure message.
    pub assertions: Vec<String>,
    /// True when the test does not run, or cannot fail on its assertions.
    pub ignored: bool,
    /// True when a `return` or a `?` comes before the first assertion.
    pub early_exit: bool,
    /// A test or a helper.
    pub kind: ItemKind,
}

impl TestItem {
    /// The function name, without the module path.
    #[must_use]
    pub fn function(&self) -> &str {
        self.name.rsplit("::").next().unwrap_or(&self.name)
    }
}
