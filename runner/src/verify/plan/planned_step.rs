//! The `PlannedStep` type of the `plan` module, in its own file (CODE-13).

use crate::config::gates::Step;

use super::Verdict;

/// One step of the plan.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlannedStep {
    /// The step, in the version that runs.
    pub step: Step,
    /// What the planner decided.
    pub verdict: Verdict,
    /// True when the branch removed or changed the default-branch step, or when the run has no
    /// trusted default copy. The run then prints a `GATE-DIFF` row.
    pub gate_diff: bool,
}
