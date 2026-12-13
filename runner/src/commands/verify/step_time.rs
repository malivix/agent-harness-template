//! The timing record for a step that started or reached its deadline.

use crate::checks::Phases;

/// Wall time in milliseconds, with details only for checks that supply them.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct StepTime {
    /// The expanded step ID in plan order.
    pub step: String,
    /// Elapsed time, including the measured phases.
    pub wall_ms: u128,
    /// True only when the tier deadline prevented the step from starting.
    pub deadline_before_start: bool,
    /// Partial times for a check. They never affect the verdict.
    #[serde(flatten)]
    pub phases: Phases,
}

/// Keep the final totals last and never displace a finding or a skip reason.
pub(super) fn with_phases(
    mut report: super::Report,
    options: &super::Options,
    steps: &[StepTime],
) -> super::Report {
    if options.ci && report.code == super::ExitCode::Success {
        super::render::before_totals(
            &mut report.lines,
            steps
                .iter()
                .filter(|step| !step.phases.is_empty())
                .map(|step| format!("{} ms {}", step.step, step.phases.summary())),
        );
    }
    report
}
