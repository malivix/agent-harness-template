//! The `StepRecord` type of the `record` module, in its own file (CODE-13).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use super::{Finding, StepState};

/// The record of one step, written as `target/quality/<step>.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepRecord {
    /// The step ID from `harness/gates.toml`.
    pub step: String,
    /// How many items the step looked at. Each check states its unit.
    pub examined: u64,
    /// How many items it should have looked at, in the same unit. `None` when the step does not
    /// say it, as with most programs. A record of an older run has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected: Option<u64>,
    /// The files that it should have read and did not. The empty path stands for something that is
    /// no file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unread: Vec<PathBuf>,
    /// The end state.
    pub state: StepState,
    /// Every finding, in the order the step reported them.
    pub findings: Vec<Finding>,
}

impl StepRecord {
    /// A record of a step that says nothing about what it looked at.
    #[must_use]
    pub fn new(step: &str, state: StepState) -> Self {
        Self {
            step: step.to_owned(),
            examined: 0,
            expected: None,
            unread: Vec::new(),
            state,
            findings: Vec::new(),
        }
    }

    /// The record as pretty JSON, with lower snake case field names.
    ///
    /// # Errors
    ///
    /// Returns the serializer error. A path that is not UTF-8 cannot be written.
    pub fn to_json(&self) -> Result<String, serde_json::Error> {
        serde_json::to_string_pretty(self)
    }

    /// Reads a record from its JSON form.
    ///
    /// # Errors
    ///
    /// Returns the parser error for text that is not a record.
    pub fn from_json(text: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(text)
    }
}
