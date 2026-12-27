//! The `Problem` type of the `message` module, in its own file (CODE-13).

use super::Place;

/// One thing that is wrong.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Problem {
    /// The check that found it: the name to run again.
    pub check: Option<String>,
    /// What is wrong, without a full stop.
    pub fact: String,
    /// Where.
    pub place: Option<Place>,
    /// The text of that line in the tree that was checked.
    pub source: Option<String>,
    /// What a tool printed.
    pub quote: Vec<String>,
    /// Titles with the names below them, such as the tests that failed.
    pub lists: Vec<(String, Vec<String>)>,
    /// More facts.
    pub notes: Vec<String>,
    /// What to do.
    pub helps: Vec<String>,
}

impl Problem {
    /// The problem `fact` of `check`.
    #[must_use]
    pub fn new(check: &str, fact: impl Into<String>) -> Self {
        Self {
            check: Some(check.to_owned()),
            fact: fact.into(),
            ..Self::default()
        }
    }

    /// With one more fact.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }

    /// With one more thing to do.
    #[must_use]
    pub fn help(mut self, help: impl Into<String>) -> Self {
        self.helps.push(help.into());
        self
    }

    /// At `place`.
    #[must_use]
    pub fn at(mut self, place: Option<Place>) -> Self {
        self.place = place;
        self
    }
}
