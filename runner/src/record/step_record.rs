//! The `StepRecord` type of the `record` module, in its own file (CODE-13).

use serde::{Deserialize, Serialize};

use super::{Finding, StepState};

/// The record of one step, written as `target/quality/<step>.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepRecord {
    /// The step ID from `harness/gates.toml`.
    pub step: String,
    /// How many items the step looked at. Each check states its unit.
    pub examined: u64,
    /// The end state.
    pub state: StepState,
    /// Every finding, in the order the step reported them.
    pub findings: Vec<Finding>,
}

impl StepRecord {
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
