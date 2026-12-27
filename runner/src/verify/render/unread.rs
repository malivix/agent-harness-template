//! The rows of a step that did not read all that it should have read.

use std::collections::BTreeMap;

use super::{RowKind, StepEnd, log_line, seconds, unknown_fix, unknown_lines};
use crate::checks::CheckOutput;
use crate::engine::answer::{Gap, Reason};
use crate::walk::path_text;

/// How many names one line holds, and how many a row prints. A run prints at most 40 lines.
const NAMES_IN_LINE: usize = 10;
const NAMES: usize = 200;

pub(super) const FIX: &str = "fix: make each file readable, make it smaller, or leave it out in the settings \
                   of the step, such as `[duplicates] skip` in harness/project.toml";

/// The row of a step that can fail. What it did not read can hold a fault, so it is no pass.
pub(super) fn unread_row(end: &StepEnd<'_>, output: &CheckOutput) -> (RowKind, Vec<String>) {
    let missed = output.missed();
    let summary = format!(
        "{} of {} examined, {} not read",
        grouped(output.examined),
        grouped(output.examined.saturating_add(missed)),
        grouped(missed)
    );
    let mut lines = unknown_lines(end, output, &summary, FIX);
    // Before the end of the log, which `cut` drops first.
    lines.splice(1..1, unread_lines(output));
    (RowKind::Unknown, lines)
}

/// The row of the step `measures`. It only reports, whatever `harness/gates.toml` says of it. A
/// project can have no source file that can be read, and then the row names each. When none was
/// read and one has no reason, the engine is broken, and that must be seen.
pub(super) fn judge_measures(end: &StepEnd<'_>, output: &CheckOutput) -> (RowKind, Vec<String>) {
    match output.expected {
        Some(0) => (RowKind::Report, vec!["nothing to read".to_owned()]),
        Some(_) if output.examined == 0 && !is_each_named(output) => {
            let mut lines = unknown_lines(end, output, "examined nothing", &unknown_fix(end));
            lines.splice(1..1, unread_lines(output));
            (RowKind::Unknown, lines)
        }
        None => {
            let lines = unknown_lines(end, output, "examined nothing", &unknown_fix(end));
            (RowKind::Unknown, lines)
        }
        Some(expected) => {
            let summary = format!(
                "{} of {} files read in {}",
                grouped(output.examined),
                grouped(expected),
                seconds(end.wall)
            );
            let mut lines = vec![summary];
            if output.examined == 0 {
                lines.extend(unread_lines(output));
                lines.push(log_line(end.log));
            }
            (RowKind::Report, lines)
        }
    }
}

/// True when each thing that was not read is a file with a reason.
fn is_each_named(output: &CheckOutput) -> bool {
    let files = output.unread.iter();
    let files = files.filter(|gap| !gap.path.as_os_str().is_empty());
    output.missed() <= files.count() as u64
}

/// The names of what was not read, by reason. Many stand in one line, so a run has room for them.
pub(crate) fn unread_lines(output: &CheckOutput) -> Vec<String> {
    let mut by_reason: BTreeMap<Reason, Vec<&Gap>> = BTreeMap::new();
    for gap in output.unread.iter().take(NAMES) {
        by_reason.entry(gap.reason).or_default().push(gap);
    }
    let mut lines = Vec::new();
    for (reason, gaps) in by_reason {
        for part in gaps.chunks(NAMES_IN_LINE) {
            let names: Vec<String> = part.iter().map(|gap| name(gap)).collect();
            lines.push(format!("{reason}: {}", names.join(", ")));
        }
    }
    let named = u64::try_from(output.unread.len()).unwrap_or(u64::MAX);
    let left_out = output.unread.len().saturating_sub(NAMES);
    if left_out > 0 {
        lines.push(format!("{} more", grouped(left_out as u64)));
    }
    let nameless = output.missed().saturating_sub(named);
    if nameless > 0 {
        lines.push(format!("{} without a name", grouped(nameless)));
    }
    lines
}

fn name(gap: &Gap) -> String {
    if gap.path.as_os_str().is_empty() {
        return "the step itself".to_owned();
    }
    // A line break in a file name could start a line that a CI worker runs as a command.
    path_text(&gap.path).replace(char::is_control, "?")
}

/// A count with a comma after each three digits, such as `1,204`.
pub(crate) fn grouped(count: u64) -> String {
    let digits = count.to_string();
    let mut text = String::new();
    for (at, digit) in digits.chars().enumerate() {
        if at > 0 && (digits.len() - at).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}
