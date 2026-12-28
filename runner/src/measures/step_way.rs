//! The `StepWay` type.

use serde::Deserialize;

/// How a step runs beside the other ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum StepWay {
    /// A check of the harness. It runs beside other checks.
    Check,
    /// A program that can run beside other programs.
    Beside,
    /// A program that waits for each step before it.
    Alone,
    /// The same, and it only builds.
    Build,
}
