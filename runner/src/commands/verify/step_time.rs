//! The timing record for a step that started or reached its deadline.

/// Wall time in milliseconds.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct StepTime {
    /// The expanded step ID in plan order.
    pub step: String,
    /// Elapsed time.
    pub wall_ms: u128,
    /// True when a recorded pass stood in for the run.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reused: bool,
    /// True only when the tier deadline prevented the step from starting.
    pub deadline_before_start: bool,
}
