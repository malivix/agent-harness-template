//! The `Unmet` type of the `message` module, in its own file (CODE-13).

/// A tool that is missing or has another version, so its check cannot start.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Unmet {
    /// What is wrong with the tool, such as `ruff 0.17.6 is not installed`.
    pub fact: String,
    /// Where the harness looked, relative to the repository where possible.
    pub place: String,
    /// What to do.
    pub help: String,
}
