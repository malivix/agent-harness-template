//! The `Unmet` type of the `message` module, in its own file (CODE-13).

/// A check that cannot start because its tool is missing or has another version.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmet {
    /// The check.
    pub check: String,
    /// What is wrong with the tool, such as `ruff 0.17.6 is not installed`.
    pub fact: String,
    /// Where the harness looked, relative to the repository where possible.
    pub place: String,
    /// What to do.
    pub help: String,
}
