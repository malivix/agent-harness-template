//! The `Mutant` type.

use serde::{Deserialize, Serialize};

use super::{MutantKind, MutantState};

/// One small change of the code, and what the tests said to it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mutant {
    /// Its number in this report. Two mutants of one function that differ only in the value it
    /// returns have two numbers.
    pub id: u32,
    /// The file, relative to the project, with `/`.
    pub path: String,
    /// The line in the checkout, from 1.
    pub line: u32,
    /// What kind of change.
    pub kind: MutantKind,
    /// The function around it.
    pub function: String,
    /// The code as it is.
    pub was: String,
    /// What stood there instead.
    pub now: String,
    /// What a test must do to notice it.
    #[serde(default)]
    pub advice: String,
    /// What came of it.
    pub state: MutantState,
    /// The tests that ran it, without those that fail on the code as it is.
    #[serde(default)]
    pub reached_by: Vec<String>,
    /// The tests that failed with it. In a run for a change the first one ends the search.
    #[serde(default)]
    pub noticed_by: Vec<String>,
    /// Every test in `noticed_by` is new in this change.
    #[serde(default)]
    pub new_tests_only: bool,
    /// Why it was not tried, in a few words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    /// How many tests saw another value than the code has. Only where the switch can tell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub infected: Option<u32>,
}
