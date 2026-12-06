//! The `Tool` type of the `tools` module, in its own file (CODE-13).

use super::Install;

/// One pinned outside tool.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    /// The name of the row, which is also the name of the installed program.
    pub key: String,
    /// The exact version, such as `0.9.152`.
    pub version: String,
    /// The repository URL of the tool.
    pub source: String,
    /// The SHA-256 of a binary install.
    pub sha256: Option<String>,
    /// True when the tool runs in CI only.
    pub ci_only: bool,
    /// How the tool is installed.
    pub install: Install,
    /// The arguments that make the program print its version.
    pub version_args: Vec<String>,
}
