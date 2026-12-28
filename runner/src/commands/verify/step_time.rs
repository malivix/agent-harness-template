//! The timing record of a step.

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
    /// What the time limit of the run did to the step.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut: Option<Cut>,
}

/// How the time limit of the run ended a step.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Cut {
    /// It ran when the time was over.
    Stopped,
    /// Its turn came after the time was over.
    NotStarted,
}

impl StepTime {
    /// The time of the step `id` that ran for `wall`.
    pub(super) fn of(id: &str, wall: std::time::Duration) -> Self {
        Self {
            step: id.to_owned(),
            wall_ms: wall.as_millis(),
            reused: false,
            cut: None,
        }
    }
}
