//! The timing record for a step that started or reached its deadline.

use std::fmt::Write as _;

use crate::checks::Phases;

/// Wall time in milliseconds, with details only for checks that supply them.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct StepTime {
    /// The expanded step ID in plan order.
    pub step: String,
    /// Elapsed time, including the measured phases.
    pub wall_ms: u128,
    /// True when a recorded pass stood in for the run.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub reused: bool,
    /// True only when the tier deadline prevented the step from starting.
    pub deadline_before_start: bool,
    /// Partial times for a check. They never affect the verdict.
    #[serde(flatten)]
    pub phases: Phases,
}

/// Keep the first three by elapsed time. Equal times retain plan order.
/// Memory use stays constant even when a step expands to many units.
fn slowest(steps: &[StepTime]) -> Option<String> {
    let mut top: [Option<(usize, &StepTime)>; 3] = [None; 3];
    for (index, step) in steps.iter().enumerate() {
        if step.deadline_before_start {
            continue;
        }
        let rank = top
            .iter()
            .position(|slot| slot.is_none_or(|(_, other)| step.wall_ms > other.wall_ms));
        if let Some(rank) = rank {
            top[rank..].rotate_right(1);
            top[rank] = Some((index + 1, step));
        }
    }
    top[0]?;
    let mut line = String::from("Slowest steps (ms)");
    for (position, step) in top.into_iter().flatten() {
        let label = step_label(&step.step, position);
        write!(line, " {label}={}", step.wall_ms).ok()?;
    }
    Some(line)
}

/// Use only the configured ID. Replace unit names and long IDs with the
/// one-based position in the corresponding list. Never shorten IDs into lookalikes.
pub(super) fn step_label(step: &str, position: usize) -> String {
    let (id, unit) = step
        .split_once('@')
        .map_or((step, false), |(id, _)| (id, true));
    if id.len() > 32 {
        format!("#{position}")
    } else if unit {
        format!("{id}@#{position}")
    } else {
        id.to_owned()
    }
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
        if options.level == super::Level::Top
            && options
                .base_result
                .is_none_or(|code| code == super::ExitCode::Success)
        {
            super::render::before_totals(&mut report.lines, slowest(steps).into_iter());
        }
    }
    report
}
