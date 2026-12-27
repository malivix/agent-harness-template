//! The `Level` type of the `message` module, in its own file (CODE-13).

/// Whether a problem blocks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Level {
    /// It fails the run.
    #[default]
    Error,
    /// It does not.
    Warning,
}

impl Level {
    /// The first word of its line.
    #[must_use]
    pub fn word(self) -> &'static str {
        match self {
            Self::Error => "error",
            Self::Warning => "warning",
        }
    }
}
