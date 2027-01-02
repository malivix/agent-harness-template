//! Turns step results into rows (harness.md).
//!
//! The lines of a row are for `gate.json`: a summary, then for a `FAIL` or `UNKNOWN` row the
//! parsed diagnostics, each with its fix, or a `fix:` line and the last log lines, then the `log:`
//! line. What a run prints about a row is its [`Shown`], which [`crate::message`] lays out.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::checks::{CheckOutput, ParseContext, ParserFn};
use crate::commands::problem_line;
use crate::config::gates::{Action, Step};
use crate::config::quality::{QualityFile, Stage};
use crate::exit::ExitCode;
use crate::message::Problem;
use crate::parsers::evidence;
use crate::record::{Finding, StepRecord, StepState};
use crate::verify::plan::{BRANCH_SUFFIX, PlannedStep, Verdict};
use crate::verify::run_step::ProgramRun;

mod row;
pub use row::Row;

mod ending;
pub use ending::Ending;

mod shown;
pub use shown::{Shown, problem_of, short_path};
pub(crate) use shown::{of_mutants, result_of};

mod tested;

/// Name from a test result, excluding generic errors and unnamed failures.
pub(crate) fn failed_test_name(finding: &Finding) -> Option<&str> {
    if finding.fix != crate::parsers::generic::TEST_FIX {
        return None;
    }
    let (name, _) = tested::parts(&finding.message)?;
    (!name.trim().is_empty()).then_some(name)
}

mod step_end;
pub use step_end::StepEnd;

mod unread;
pub(crate) use unread::{grouped, unread_lines};
use unread::{judge_measures, unread_row};

/// The kind of a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// The step ran and holds no failure.
    Pass,
    /// The step failed, timed out or could not start.
    Fail,
    /// The step examined nothing, or its output did not parse.
    Unknown,
    /// The tool of the step is missing, so it did not run.
    Missing,
    /// The step waits for `--ci`.
    Defer,
    /// A skip rule decided that the step has no inputs.
    Skip,
    /// A `report_only` step ran. Its findings never fail the run.
    Report,
    /// The branch removed or changed this default-branch step.
    GateDiff,
}

impl RowKind {
    /// The label the row prints with.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Pass => "PASS",
            Self::Fail => "FAIL",
            Self::Unknown => "UNKNOWN",
            Self::Missing => "MISSING",
            Self::Defer => "DEFER",
            Self::Skip => "SKIP",
            Self::Report => "REPORT",
            Self::GateDiff => "GATE-DIFF",
        }
    }

    /// True for a row that fails the run.
    #[must_use]
    pub fn fails(self) -> bool {
        matches!(self, Self::Fail | Self::Unknown)
    }
}

/// How a program run under the kill limit `limit` ended. The parser reads the output, with
/// `context`, only when the run had no fault and did not time out. After a time limit only what the
/// output says about tests is read: a report can be cut.
#[must_use]
pub fn program_ending(
    run: &ProgramRun,
    limit: Duration,
    parser: ParserFn,
    context: &ParseContext<'_>,
) -> Ending {
    if let Some(fault) = &run.fault {
        return Ending::Fault(fault.clone());
    }
    if run.timed_out {
        let seen = Box::new(evidence::read(&run.output, context));
        return Ending::TimedOut { limit, seen };
    }
    Ending::Exited {
        status: run.output.status,
        signal: run.output.signal,
        parsed: parser(&run.output, context).map_err(|error| error.to_string()),
    }
}

/// The fix line of a step that could not start: `tools install` for a pinned step, else the
/// program to install, since `tools install` installs pinned tools only.
fn fault_fix(step: &Step) -> String {
    match (&step.tool, &step.action) {
        (Some(_), _) | (None, Action::Check(_)) => {
            "fix: install its tool with cargo xtask tools install, or correct `program` \
             in harness/gates.toml"
                .to_owned()
        }
        (None, Action::Program { program, .. }) => format!(
            "fix: install {program} or put it on the PATH (the check pins no `tool`, so tools \
             install skips it), or correct `program` in harness/gates.toml"
        ),
    }
}

const TIMEOUT_FIX: &str = "fix: find the slow part of the step from its log, or give the run more \
                           time with `run_limit_s` under [repo] in harness/project.toml";
/// The same in the words of a run.
const TIMEOUT_HELP: &str = "find the slow part in the log, or give the run more time: \
                            `run_limit_s` under `[repo]` in harness/project.toml";
/// The same when a test is known that never ended.
const ENDLESS_HELP: &str = "repair the tests that never ended first; `run_limit_s` under `[repo]` \
                            in harness/project.toml gives the run more time";

/// The row and the record of one step that was planned to run.
#[must_use]
pub fn step_row(end: &StepEnd<'_>) -> (Row, StepRecord) {
    run_row(end, None)
}

/// How much the step should have read, and what it left out.
fn left_out(ending: &Ending) -> (Option<u64>, Vec<PathBuf>) {
    if let Ending::Checked(output)
    | Ending::Exited {
        parsed: Ok(output), ..
    } = ending
    {
        let unread = output.unread.iter().map(|gap| gap.path.to_path_buf());
        (output.expected, unread.collect())
    } else {
        (None, Vec::new())
    }
}

/// Keep successful units' counts even when a sibling failed to collect its inputs.
pub(crate) fn run_row(end: &StepEnd<'_>, incomplete: Option<&str>) -> (Row, StepRecord) {
    let id = end.step.id.clone();
    let (mut kind, mut lines, examined, findings) = outcome(end, incomplete);
    let broken = kind.fails() && only_reports(end.step, end.quality);
    let mut shown = shown::shown(end, kind, incomplete);
    if broken {
        shown = shown::broken(shown);
        // One line, with the fix that the step names.
        let fix = lines.iter().find_map(|line| line.strip_prefix("fix: "));
        let fix = fix.map_or_else(String::new, |fix| format!(" Fix: {fix}."));
        let (broke, log) = (broke_line(lines.first()), end.log.display());
        lines = vec![format!("{broke}{fix} Log: {log}")];
        let found = findings.iter().take(REPORT_ROW_SHOWN);
        lines.extend(found.map(|finding| problem_line(&id, finding)));
        kind = RowKind::Report;
    }
    let state = match kind {
        _ if broken => StepState::Unknown,
        RowKind::Fail => StepState::Fail,
        RowKind::Unknown | RowKind::Missing => StepState::Unknown,
        RowKind::Defer | RowKind::Skip => StepState::Skipped,
        RowKind::Pass | RowKind::Report | RowKind::GateDiff => StepState::Ok,
    };
    let (expected, unread) = left_out(end.ending);
    let record = StepRecord {
        examined,
        expected,
        unread,
        findings,
        ..StepRecord::new(&id, state)
    };
    (
        Row {
            id,
            kind,
            report_findings: (kind == RowKind::Report).then_some(record.findings.len()),
            did_not_finish: broken || did_not_finish(end, kind),
            lines,
            shown,
        },
        record,
    )
}

/// The kind and lines of a step that ended, what it examined and what it found.
fn outcome(
    end: &StepEnd<'_>,
    incomplete: Option<&str>,
) -> (RowKind, Vec<String>, u64, Vec<Finding>) {
    match end.ending {
        Ending::Fault(text) => {
            let fix = fault_fix(end.step);
            (RowKind::Fail, fail_lines(text, &fix, end), 0, Vec::new())
        }
        Ending::DeadlineBeforeStart { limit } => {
            let summary = format!(
                "not started: the time of the run was over ({} s limit)",
                limit.as_secs()
            );
            let fix = "fix: check earlier steps in timing.json and rerun the tier";
            (RowKind::Fail, fail_lines(&summary, fix, end), 0, Vec::new())
        }
        Ending::TimedOut { limit, .. } => {
            let summary = format!("timeout after {} s", limit.as_secs());
            (
                RowKind::Fail,
                fail_lines(&summary, TIMEOUT_FIX, end),
                0,
                Vec::new(),
            )
        }
        Ending::Checked(output) => {
            let (mut kind, mut lines) = judge(end, Some(0), output);
            if let Some(reason) = incomplete
                && !kind.fails()
            {
                kind = RowKind::Unknown;
                lines = unknown_lines(
                    end,
                    output,
                    reason,
                    "fix: restore the missing input and rerun the check",
                );
            }
            // The gate record keeps only the header of a passing row.
            if let (Some(reason), Some(summary)) = (&output.note, lines.first_mut()) {
                summary.push_str(", ");
                summary.push_str(reason);
            }
            (kind, lines, output.examined, output.findings.clone())
        }
        Ending::Exited { status, parsed, .. } => match parsed {
            Ok(output) => {
                let (kind, mut lines) = judge(end, *status, output);
                if let (true, 0, Some(why)) = (kind.fails(), output.examined, &output.note) {
                    lines.splice(1..1, [format!("note: {why}")]);
                }
                (kind, lines, output.examined, output.findings.clone())
            }
            Err(text) => {
                let summary = format!("output did not parse: {text}");
                let fix = "fix: check the tool version against harness/tools.toml (HAR-11)";
                let lines = fail_lines(&summary, fix, end);
                (RowKind::Unknown, lines, 0, Vec::new())
            }
        },
    }
}

/// True when nothing that `step` finds can fail a run: it says so itself, or it is a check whose
/// rows all report. The form of a commit and the measures only report, whatever the files say.
#[must_use]
pub(crate) fn only_reports(step: &Step, quality: &QualityFile) -> bool {
    let Action::Check(check) = &step.action else {
        return step.report_only;
    };
    let id = step.id.split('@').next().unwrap_or(&step.id);
    let mut rows = quality.rows.iter().filter(|row| row.step == id).peekable();
    step.report_only
        || [crate::checks::commits::ID, crate::checks::measures::ID].contains(&check.as_str())
        || (rows.peek().is_some() && rows.all(|row| row.stage != Stage::Gate))
}

/// The one line of a step that only reports and gave no report.
fn broke_line(why: Option<&String>) -> String {
    let why = why.map_or("no result", String::as_str);
    format!("broke: {why}. It only reports, so the run goes on.")
}

/// The row of a step that only reports and could not run.
pub(crate) fn broken_row(id: &str, why: &str) -> Row {
    // An error can hold a fix or a listing after its first line. The report is one line.
    let first = why.lines().next().map(str::to_owned);
    Row {
        id: id.to_owned(),
        kind: RowKind::Report,
        report_findings: Some(0),
        did_not_finish: true,
        lines: vec![broke_line(first.as_ref())],
        shown: Shown {
            line: Some(shown::broke_line(
                first.as_deref().unwrap_or("no result"),
                None,
            )),
            ..Shown::default()
        },
    }
}

/// The one line on the form of the commits. The log has the rest.
fn judge_commits(end: &StepEnd<'_>, output: &CheckOutput) -> (RowKind, Vec<String>) {
    let Some(first) = output.findings.first() else {
        let line = format!("{} examined in {}", output.examined, seconds(end.wall));
        return (RowKind::Pass, vec![line]);
    };
    let count = output.findings.len();
    let more = if count > 1 { ", first" } else { "" };
    (
        RowKind::Report,
        vec![format!("{count} to correct{more}: {}", first.message)],
    )
}

/// The fix line of a step that examined nothing.
const UNKNOWN_FIX: &str = "fix: the step examined nothing though it has inputs; check that its \
                           tool ran and its parser reads the output (HAR-09)";

/// The fix line of a step that examined nothing: the step's own, else [`UNKNOWN_FIX`].
fn unknown_fix(end: &StepEnd<'_>) -> String {
    if let Some(report) = &end.step.parse.nextest {
        return format!(
            "fix: check `.junit-{}/{}` in this run. Check the store, counts and case names",
            end.step.id,
            report.path()
        );
    }
    crate::parsers::empty_fix(end.step.parse.parser_of(&end.step.id))
        .map_or_else(|| UNKNOWN_FIX.to_owned(), |fix| format!("fix: {fix}"))
}

/// The kind and lines of a step that returned a record.
///
/// A finding whose `(qm, step)` has no QM row makes the step `UNKNOWN` (HAR-10). A
/// `report_only` step then follows [`judge_report`]. Any other step fails on a finding on a
/// gate row or a non-zero exit, and is `UNKNOWN` when it examined nothing (HAR-09) or left out
/// something that it should have examined. A step without a gate row only reports what it left out. A `skipped` reason gives a `SKIP` row only with no finding and a zero exit, so a skip never
/// hides a failure.
fn judge(end: &StepEnd<'_>, status: Option<i32>, output: &CheckOutput) -> (RowKind, Vec<String>) {
    if let Some(reason) = &output.skipped
        && output.findings.is_empty()
        && output.missed() == 0
        && status == Some(0)
    {
        return (RowKind::Skip, vec![reason.clone()]);
    }
    if matches!(&end.step.action, Action::Check(check) if check == crate::checks::commits::ID) {
        return judge_commits(end, output);
    }
    let id = end.step.id.as_str();
    let rows_id = rows_id(end);
    let unrowed: Vec<&str> = output
        .findings
        .iter()
        .filter(|finding| stage_of(end.quality, rows_id, &finding.qm).is_none())
        .map(|finding| finding.qm.as_str())
        .collect();
    if let Some(qm) = unrowed.first() {
        let summary = format!("finding on {qm}, which has no QM row for step {id}");
        let fix = format!(
            "fix: add the ({qm}, {id}) row to harness/quality.toml, or report the finding under \
             the step's own QM ID (HAR-10)"
        );
        return (RowKind::Unknown, fail_lines(&summary, &fix, end));
    }
    if matches!(&end.step.action, Action::Check(check) if check == crate::checks::measures::ID) {
        return judge_measures(end, output);
    }
    if end.step.report_only {
        return judge_report(end, status, output);
    }
    let failing: Vec<String> = output
        .findings
        .iter()
        .filter(|finding| stage_of(end.quality, rows_id, &finding.qm) == Some(Stage::Gate))
        .map(|finding| problem_line(id, finding))
        .collect();
    if !failing.is_empty() {
        let mut lines = vec![format!("{} failing findings", failing.len())];
        lines.extend(failing);
        lines.push(log_line(end.log));
        return (RowKind::Fail, lines);
    }
    if status != Some(0) {
        return exit_failure(end, status);
    }
    judge_pass(end, output)
}

/// [`judge`] for a step that ended well and has no finding on a gate row.
fn judge_pass(end: &StepEnd<'_>, output: &CheckOutput) -> (RowKind, Vec<String>) {
    let (id, rows_id) = (end.step.id.as_str(), rows_id(end));
    if output.missed() > 0 {
        let (kind, lines) = unread_row(end, output);
        // The findings of such a step cannot fail a run, so what it did not read cannot either.
        let mut own = end.quality.rows.iter().filter(|row| row.step == rows_id);
        let can_fail = own.clone().next().is_none() || own.any(|row| row.stage == Stage::Gate);
        return (if can_fail { kind } else { RowKind::Report }, lines);
    }
    if output.examined == 0 {
        let fix = unknown_fix(end);
        return (
            RowKind::Unknown,
            unknown_lines(end, output, "examined nothing", &fix),
        );
    }
    let mut summary = format!("{} examined in {}", output.examined, seconds(end.wall));
    if output.findings.is_empty() {
        let note = output.note.iter().map(|note| format!("note: {note}"));
        return (RowKind::Pass, [summary].into_iter().chain(note).collect());
    }
    summary = format!(
        "{summary}, {} findings on rows that do not gate",
        output.findings.len()
    );
    // Report findings print, so the agent and the reviewer see them (owner decision
    // 2026-12-02). They never fail the run.
    let mut lines = vec![summary];
    lines.extend(
        output
            .findings
            .iter()
            .take(REPORT_SHOWN)
            .map(|finding| problem_line(id, finding)),
    );
    if output.findings.len() > REPORT_SHOWN {
        lines.push(log_line(end.log));
    }
    (RowKind::Pass, lines)
}

fn unknown_lines(end: &StepEnd<'_>, output: &CheckOutput, reason: &str, fix: &str) -> Vec<String> {
    let mut lines = fail_lines(reason, fix, end);
    let why = output.findings.iter().take(REPORT_SHOWN);
    lines.splice(1..1, why.map(|finding| problem_line(&end.step.id, finding)));
    lines
}

/// The step ID whose QM rows judge the step: the base ID of a branch copy that the planner
/// renamed with [`BRANCH_SUFFIX`] and made a report, else the step's own ID, without the
/// `@<unit>` of a monorepo per-unit row.
fn rows_id<'a>(end: &StepEnd<'a>) -> &'a str {
    // A monorepo per-unit row `<step>@<unit>` is judged by the rows of `<step>`.
    let id = end.step.id.split('@').next().unwrap_or(&end.step.id);
    match (end.step.report_only, id.strip_suffix(BRANCH_SUFFIX)) {
        (true, Some(base)) => base,
        _ => id,
    }
}

/// A `report_only` step: `REPORT`, whatever the findings. After a signal, a non-zero exit with no
/// finding or no examined thing there is no report, and [`run_row`] says that it broke.
fn judge_report(
    end: &StepEnd<'_>,
    status: Option<i32>,
    output: &CheckOutput,
) -> (RowKind, Vec<String>) {
    let crashed = status.is_none() || (status != Some(0) && output.findings.is_empty());
    if crashed {
        return exit_failure(end, status);
    }
    if output.examined == 0 {
        let mut lines = fail_lines("examined nothing", &unknown_fix(end), end);
        // The reason says which of several causes the fix has to look at.
        lines.splice(1..1, unread_lines(output));
        return (RowKind::Unknown, lines);
    }
    let summary = if broke(end, output) {
        format!(
            "DID NOT FINISH, so it checked nothing, in {}",
            seconds(end.wall)
        )
    } else {
        let all = match output.missed() {
            0 => String::new(),
            missed => format!(" of {}", grouped(output.examined.saturating_add(missed))),
        };
        format!(
            "{} findings, {}{all} examined in {}",
            output.findings.len(),
            output.examined,
            seconds(end.wall)
        )
    };
    let mut lines = vec![summary];
    // A report that nobody sees finds nothing. An audit that could not run ends here too.
    let shown = output.findings.iter().take(REPORT_ROW_SHOWN);
    lines.extend(shown.map(|finding| problem_line(&end.step.id, finding)));
    lines.extend(unread_lines(output));
    if !output.findings.is_empty() {
        lines.push(log_line(end.log));
    }
    (RowKind::Report, lines)
}

/// True when the step could not start, or its program did not end by itself or broke.
fn did_not_finish(end: &StepEnd<'_>, kind: RowKind) -> bool {
    match end.ending {
        Ending::Checked(_) => false,
        Ending::Exited { status, parsed, .. } => {
            let broken = |output| kind == RowKind::Report && broke(end, output);
            status.is_none() || parsed.as_ref().is_ok_and(broken)
        }
        Ending::DeadlineBeforeStart { .. } | Ending::TimedOut { .. } | Ending::Fault(_) => true,
    }
}

/// True when the program of a report step did not finish. The `pattern` names what the tool can
/// find. An exit code alone is then no finding. It does not fail the run: an outage of an advisory
/// service must not stop each merge.
fn broke(end: &StepEnd<'_>, output: &CheckOutput) -> bool {
    let is_exit = |found: &Finding| found.message.starts_with(crate::parsers::generic::EXITED);
    end.step.parse.pattern.is_some() && output.findings.iter().any(is_exit)
}

/// The `FAIL` row of a step that exited non-zero, or was ended by a signal, with no failing
/// finding.
fn exit_failure(end: &StepEnd<'_>, status: Option<i32>) -> (RowKind, Vec<String>) {
    let summary = match status {
        Some(code) => format!("exited with {code}"),
        None => "ended by a signal".to_owned(),
    };
    let fix = "fix: read the log lines below; the parser found no diagnostic";
    (RowKind::Fail, fail_lines(&summary, fix, end))
}

/// The lines of a failure with no parsed diagnostic: the summary, the fix, the log tail and
/// the log path.
fn fail_lines(summary: &str, fix: &str, end: &StepEnd<'_>) -> Vec<String> {
    let mut lines = vec![summary.to_owned(), fix.to_owned()];
    // Keep tool output distinct from the runner's diagnostic markers.
    // The answer of an adapter is one long line for programs. The log has it.
    let is_answer = end.step.parse.asks_adapter(&end.step.id);
    let tail = end.tail.iter().filter(|_| !is_answer);
    lines.extend(tail.map(|line| {
        if line.starts_with("log: ") || line.starts_with("fix: ") {
            format!("  {line}")
        } else {
            line.clone()
        }
    }));
    lines.push(log_line(end.log));
    lines
}

/// The line that names a log.
#[must_use]
pub fn log_line(log: &Path) -> String {
    format!("log: {}", log.display())
}

fn seconds(wall: Duration) -> String {
    format!("{:.1} s", wall.as_secs_f64())
}

/// The stage of the QM row of `qm` for the step `step`, or `None` when there is no row.
#[must_use]
pub fn stage_of(quality: &QualityFile, step: &str, qm: &str) -> Option<Stage> {
    quality
        .rows
        .iter()
        .find(|row| row.step == step && row.qm == qm)
        .map(|row| row.stage)
}

/// The most report findings a passing row prints before it names its log.
pub(crate) const REPORT_SHOWN: usize = 10;

/// The most findings that a `REPORT` row prints. A coverage report can have hundreds.
const REPORT_ROW_SHOWN: usize = 3;

/// The most lines of a failing row in the gate record, its log line included (QM-102).
pub const FAIL_MAX: usize = 200;

/// The row of a step the planner skipped or deferred, or `None` for a step that runs and for
/// a removed step, which has only its `GATE-DIFF` row.
#[must_use]
pub fn verdict_row(planned: &PlannedStep) -> Option<Row> {
    let id = &planned.step.id;
    let mut shown = Shown::default();
    let (kind, lines) = match &planned.verdict {
        Verdict::Run | Verdict::Removed => return None,
        Verdict::Broken(why) => return Some(broken_row(id, why)),
        Verdict::Skip(reason) => (RowKind::Skip, vec![reason.clone()]),
        Verdict::Lost(gone) => {
            let help = format!(
                "restore the input or get the owner's approval to retire or replace `{id}` in \
                 `harness/gates.toml`"
            );
            let fact = format!("no result: its input `{gone}` is missing");
            shown = Shown::new(id, "no result", &fact, &help);
            let lines = vec![
                format!("missing step input `{gone}`"),
                format!("fix: {help}"),
            ];
            (RowKind::Unknown, lines)
        }
        Verdict::CiUnavailable => {
            let fact = "no result: only CI runs it, and HARNESS_CI_UNAVAILABLE=1 says that CI is \
                        down";
            let help = "restore CI and rerun the check on this commit";
            shown = Shown::new(id, "no result", fact, help);
            let lines = vec![
                "CI unavailable (HARNESS_CI_UNAVAILABLE=1)".to_owned(),
                format!("fix: {help}"),
            ];
            (RowKind::Unknown, lines)
        }
        Verdict::Missing(tool) => {
            let fact = format!("did not run: {}", tool.fact);
            let mut problem = Problem::new(id, fact).help(tool.help.clone());
            problem.notes = vec![format!("looked in {}", tool.place)];
            shown.problems.push(problem);
            let lines = vec![
                format!("{} in {}", tool.fact, tool.place),
                format!("fix: {}", tool.help),
            ];
            (RowKind::Missing, lines)
        }
        Verdict::Defer => (RowKind::Defer, vec!["runs with --ci".to_owned()]),
    };
    Some(Row {
        report_findings: None,
        did_not_finish: kind == RowKind::Missing,
        id: id.clone(),
        kind,
        lines,
        shown,
    })
}

/// The `GATE-DIFF` row of a step, with the reason it ran in the default-branch version or
/// as the branch copy.
#[must_use]
pub fn gate_diff_row(id: &str, reason: &str) -> Row {
    Row {
        report_findings: None,
        did_not_finish: false,
        id: id.to_owned(),
        kind: RowKind::GateDiff,
        lines: vec![reason.to_owned()],
        shown: Shown::default(),
    }
}

/// The exit code of a run with `rows`: a failure counts more than a missing tool.
#[must_use]
pub fn code_of(rows: &[Row]) -> ExitCode {
    if rows.iter().any(|row| row.kind.fails()) {
        ExitCode::Failed
    } else if rows.iter().any(|row| row.kind == RowKind::Missing) {
        ExitCode::Environment
    } else {
        ExitCode::Success
    }
}

/// Every row of the run for the gate record: each row's header, each failing row in full
/// and cut to [`FAIL_MAX`] lines, then the last line. `evidence` copies them to `gate.txt`.
#[must_use]
pub fn record_lines(rows: &[Row], logs: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    for row in rows {
        if row.kind.fails() || row.kind == RowKind::Missing {
            lines.extend(cut(block(row), FAIL_MAX));
        } else {
            lines.push(header(row));
        }
    }
    lines.push(last_line(rows, logs));
    lines
}

/// The header and the detail lines of a row.
fn block(row: &Row) -> Vec<String> {
    let mut lines = vec![header(row)];
    lines.extend(row.lines.iter().skip(1).cloned());
    lines
}

/// The label, the ID and the summary of a row, on one line.
fn header(row: &Row) -> String {
    match row.lines.first() {
        Some(summary) => format!("{:<9} {}: {summary}", row.kind.label(), row.id),
        None => format!("{:<9} {}", row.kind.label(), row.id),
    }
}

/// `N passed, N failed, N unknown, N deferred, N skipped. Logs: <path>`. A `REPORT` row with
/// findings did not pass, so it has its own count.
fn last_line(rows: &[Row], logs: &Path) -> String {
    let count = |kinds: &[RowKind]| rows.iter().filter(|row| kinds.contains(&row.kind)).count();
    let found = |row: &&Row| row.report_findings.is_some_and(|findings| findings > 0);
    let reports = rows.iter().filter(found).count();
    let note = [
        (count(&[RowKind::Missing]), "without their tool"),
        (reports, "with findings to read"),
    ];
    let note = note.iter().filter(|(number, _)| *number > 0);
    let note: Vec<String> = note
        .map(|(number, what)| format!(", {number} {what}"))
        .collect();
    let note = note.concat();
    format!(
        "{} passed, {} failed, {} unknown, {} deferred, {} skipped{note}. Logs: {}",
        count(&[RowKind::Pass, RowKind::Report]) - reports,
        count(&[RowKind::Fail]),
        count(&[RowKind::Unknown]),
        count(&[RowKind::Defer]),
        count(&[RowKind::Skip]),
        logs.display()
    )
}

/// Cuts `lines` to at most `max` lines. It always keeps line 0, the row's header. It keeps
/// each `fix:` and `log:` line while room is left, fills the rest with the first lines, and
/// puts one line that counts the cut lines last, after the kept fix and log lines.
#[must_use]
pub fn cut(lines: Vec<String>, max: usize) -> Vec<String> {
    if lines.len() <= max {
        return lines;
    }
    if max < 2 {
        return lines.into_iter().take(max).collect();
    }
    let is_kept = |line: &str| line.starts_with("fix: ") || line.starts_with("log: ");
    let mut kept: Vec<usize> = (1..lines.len())
        .filter(|&index| lines.get(index).is_some_and(|line| is_kept(line)))
        .collect();
    kept.truncate(max - 2);
    let front = max - 1 - kept.len();
    let keep: BTreeSet<usize> = (0..front).chain(kept).collect();
    let cut_count = lines.len() - keep.len();
    let mut out: Vec<String> = lines
        .into_iter()
        .enumerate()
        .filter(|(index, _)| keep.contains(index))
        .map(|(_, line)| line)
        .collect();
    out.push(format!("... {cut_count} lines cut; the log holds them"));
    out
}

#[cfg(test)]
mod tests;
