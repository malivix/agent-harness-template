//! The `IgnoreRule` type of the `git` module, in its own file (CODE-13).

use std::path::PathBuf;

/// The ignore rule that matches a path, as `git check-ignore -v` prints it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IgnoreRule {
    /// The file that holds the rule, such as `.gitignore`.
    pub source: PathBuf,
    /// The 1-based line of the rule in `source`.
    pub line: Option<u32>,
    /// The pattern, such as `*.lock`.
    pub pattern: String,
}
