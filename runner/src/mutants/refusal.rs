//! The `Refusal` type.

/// Why the mutants of a language, or all of them, did not run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Refusal {
    /// The reason, in a few words.
    pub why: String,
    /// What helps.
    pub help: String,
}

impl Refusal {
    /// The reason `why` with the `help`. A reason often holds what a tool of the project printed, so
    /// passwords in it are hidden.
    #[must_use]
    pub fn new(why: impl Into<String>, help: impl Into<String>) -> Self {
        Self {
            why: super::quiet::quiet(&why.into()),
            help: help.into(),
        }
    }
}
