//! The `Mode` type of the `quality` module, in its own file (CODE-13).

use serde::{Deserialize, Serialize};

/// How a measure's value is recorded in the history.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The value can fail a run.
    Gate,
    /// The value is reported only.
    Report,
}
