//! The `MutantState` type.

use serde::{Deserialize, Serialize};

/// What came of a mutant.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutantState {
    /// A test failed, or the program broke.
    Noticed,
    /// The tests did not end in time. The change can hang, or the computer is busy: nobody knows.
    Slow,
    /// Each test of the project was asked, and every one that ran it passed.
    Survived,
    /// All tests were asked, and none ran it.
    Unreached,
    /// Nobody knows. `Mutant::why` says the reason.
    NotTried,
    /// The compiler makes the same program from it.
    Equal,
}

impl MutantState {
    /// True for a mutant that the tests answered.
    #[must_use]
    pub fn is_tried(self) -> bool {
        matches!(self, Self::Noticed | Self::Survived)
    }

    /// True when the tests noticed it.
    #[must_use]
    pub fn is_noticed(self) -> bool {
        self == Self::Noticed
    }

    /// True when nobody knows what the tests say to it.
    #[must_use]
    pub fn is_open(self) -> bool {
        matches!(self, Self::Slow | Self::NotTried)
    }
}
