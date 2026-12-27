//! The positions of dead links for the scheduled QM-82 step, one `path:line:column` line each.
//! The raw streams stay in the run folder, which the scheduled workflow uploads (R-394).

use super::{Action, Step, TAIL_LINES, run_step};
use std::collections::BTreeMap;
use std::num::NonZeroU32;
use std::path::Path;

use crate::message::{Problem, count as counted};
use crate::verify::render::{Shown, short_path};

/// Match the shipped step. Leave other parsers, directories and CLI options alone.
pub(super) fn supports(step: &Step) -> bool {
    let Action::Program { program, args } = &step.action else {
        return false;
    };
    step.id == "links-online"
        && program == "lychee"
        && step.tool.as_deref() == Some("lychee")
        && step.dir.is_none()
        && !step.report_only
        && step.parse.parser.as_deref() == Some("exit-code")
        && step.parse.measure.as_deref() == Some("QM-82")
        && step.parse.pattern.is_none()
        && args.iter().any(|arg| arg == "--no-progress")
        && args.iter().filter(|arg| arg.starts_with('-')).all(|arg| {
            matches!(
                arg.as_str(),
                "--no-progress" | "--exclude-path" | "--accept" | "--offline"
            )
        })
}

/// What the console shows of a failed link step.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Console {
    /// The end of the raw log, as for each other step.
    Tail,
    /// The positions alone: the scheduled CI gate.
    Positions,
}

const UNAVAILABLE: &str = "the places of the links are not known";

/// What the console shows in place of the raw streams.
pub(super) struct Report {
    /// The counts.
    pub(super) line: String,
    /// The first positions, and how many more the log holds.
    pub(super) positions: Vec<String>,
    /// The timeout count of a consistent report with no error. A timeout does not
    /// show a dead link: a server can stall the address of the worker.
    pub(super) timeouts_only: Option<usize>,
}

impl Report {
    pub(super) fn new() -> Self {
        Self {
            line: UNAVAILABLE.to_owned(),
            positions: Vec::new(),
            timeouts_only: None,
        }
    }

    pub(super) fn fix(&self) -> &'static str {
        if self.line == UNAVAILABLE {
            "fix: run cargo xtask verify scheduled --step links-online at this commit"
        } else {
            "fix: correct the link at each position; the log holds its URL and status"
        }
    }

    /// What the run says about the links. A timeout is no finding that blocks.
    pub(super) fn shown(&self, id: &str, code: i32, log: &Path) -> Shown {
        let fact = format!("`lychee` ended with exit code {code}: {}", self.line);
        let mut problem = Problem::new(id, fact);
        problem.quote.clone_from(&self.positions);
        let problem = problem.note(format!("full log: {}", short_path(log)));
        let (result, problem) = if let Some(number) = self.timeouts_only {
            (
                counted(number, "timeout"),
                problem
                    .note("a timeout does not show a dead link")
                    .help("check these links if they time out again"),
            )
        } else {
            let help = self.fix().trim_start_matches("fix: ");
            (format!("exit code {code}"), problem.help(help))
        };
        Shown {
            result,
            problems: vec![problem],
            ..Shown::default()
        }
    }

    /// The runner has already saved both streams. The exit-code parser needs
    /// only the original status and one safe line, even at the gate stage.
    pub(super) fn redact(&mut self, run: &mut run_step::ProgramRun) {
        if run.output.status == Some(2)
            && !run.timed_out
            && run.fault.is_none()
            && let Some(report) = parse(&run.output.stdout)
        {
            *self = report;
        }
        let mut parts = vec![self.line.clone()];
        parts.extend(self.positions.iter().cloned());
        run.output.stdout = parts.join("; ").into_bytes();
        run.output.stderr.clear();
    }
}

#[derive(serde::Deserialize)]
struct Summary {
    total: usize,
    errors: usize,
    timeouts: usize,
    error_map: BTreeMap<String, Vec<Entry>>,
    timeout_map: BTreeMap<String, Vec<Entry>>,
}

#[derive(serde::Deserialize)]
struct Entry {
    span: Span,
}

#[derive(serde::Deserialize, Ord, PartialOrd, PartialEq, Eq)]
struct Span {
    line: NonZeroU32,
    column: NonZeroU32,
}

/// Read the JSON report. `None` when its counts and its lists do not agree.
fn parse(bytes: &[u8]) -> Option<Report> {
    let summary: Summary = serde_json::from_slice(bytes).ok()?;
    let (errors, timeouts) = (summary.errors, summary.timeouts);
    let count = errors.checked_add(timeouts)?;
    if count == 0 || count > summary.total {
        return None;
    }
    let mut positions = lines(summary.error_map, "");
    if positions.len() != errors {
        return None;
    }
    positions.extend(lines(summary.timeout_map, " (timeout)"));
    if positions.len() != count {
        return None;
    }
    if count > TAIL_LINES {
        positions.truncate(TAIL_LINES);
        positions.push(format!(
            "... {} more; the log holds them",
            count - TAIL_LINES
        ));
    }
    Some(Report {
        line: format!(
            "{}, {}",
            counted(timeouts, "timeout"),
            counted(errors, "error")
        ),
        positions,
        timeouts_only: (errors == 0).then_some(timeouts),
    })
}

fn lines(map: BTreeMap<String, Vec<Entry>>, note: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (path, mut entries) in map {
        let path = printable(&path);
        entries.sort_unstable_by(|left, right| left.span.cmp(&right.span));
        out.extend(
            entries
                .iter()
                .map(|Entry { span }| format!("{path}:{}:{}{note}", span.line, span.column)),
        );
    }
    out
}

/// A file name can hold a line break or a workflow marker, which GitHub runs as a command.
fn printable(path: &str) -> String {
    path.replace(char::is_control, "?")
        .replace("::", ": :")
        .replace("##[", "# #[")
}
