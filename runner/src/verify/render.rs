//! Turns step results into rows, and rows into the lines `verify` prints (harness.md).
//!
//! A row's first line is its summary and prints after its label. The other lines print only
//! for a `FAIL` or `UNKNOWN` row: the parsed diagnostics, each with its fix, or a `fix:` line
//! and the last log lines, then the `log:` line.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::checks::{CheckOutput, ParseContext, ParserFn};
use crate::commands::problem_line;
use crate::config::gates::Action;
use crate::config::quality::{QualityFile, Stage};
use crate::exit::ExitCode;
use crate::record::{Finding, StepRecord, StepState};
use crate::verify::plan::{BRANCH_SUFFIX, PlannedStep, Verdict};
use crate::verify::run_step::ProgramRun;

mod row;
pub use row::Row;

mod ending;
pub use ending::Ending;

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
/// `context`, only when the run had no fault and did not time out.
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
        return Ending::TimedOut { limit };
    }
    Ending::Exited {
        status: run.output.status,
        parsed: parser(&run.output, context).map_err(|error| error.to_string()),
    }
}

/// The fix line of a step that could not start: `tools install` for a pinned step, else the
/// program to install, since `tools install` installs pinned tools only.
fn fault_fix(step: &crate::config::gates::Step) -> String {
    match (&step.tool, &step.action) {
        (Some(_), _) | (None, Action::Check(_)) => {
            "fix: install the step's tool with cargo xtask tools install, or correct `program` \
             in harness/gates.toml"
                .to_owned()
        }
        (None, Action::Program { program, .. }) => format!(
            "fix: install {program} or put it on the PATH (the step pins no `tool`, so tools \
             install skips it), or correct `program` in harness/gates.toml"
        ),
    }
}

const TIMEOUT_FIX: &str = "fix: find the slow part of the step from its log; raising `timeout_s` in \
                           harness/gates.toml needs the owner";
/// A `report_only` step that timed out adds this to the fix line.
const REPORT_FIX: &str = "; `report_only` covers findings, not a timeout";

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
    let (kind, lines, examined, findings) = match end.ending {
        Ending::Fault(text) => {
            let fix = fault_fix(end.step);
            (RowKind::Fail, fail_lines(text, &fix, end), 0, Vec::new())
        }
        Ending::DeadlineBeforeStart { limit } => {
            let summary = format!("not started: tier timeout ({} s limit)", limit.as_secs());
            let fix = "fix: check earlier steps in timing.json and rerun the tier";
            (RowKind::Fail, fail_lines(&summary, fix, end), 0, Vec::new())
        }
        Ending::TimedOut { limit } => {
            let summary = format!("timeout after {} s", limit.as_secs());
            let note = if end.step.report_only { REPORT_FIX } else { "" };
            let fix = format!("{TIMEOUT_FIX}{note}");
            let lines = fail_lines(&summary, &fix, end);
            (RowKind::Fail, lines, 0, Vec::new())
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
        Ending::Exited { status, parsed } => match parsed {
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
    };
    let state = match kind {
        RowKind::Fail => StepState::Fail,
        RowKind::Unknown => StepState::Unknown,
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
            did_not_finish: did_not_finish(end, kind),
            lines,
        },
        record,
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

/// A `report_only` step: a signal, or a non-zero exit with no finding, fails. A step that
/// examined nothing is `UNKNOWN`. Anything else is `REPORT`, whatever the findings.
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
        Ending::Exited { status, parsed } => {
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

/// The most lines a report pass prints, its last line included (QM-102).
pub const PASS_MAX: usize = 30;

/// The most lines a failing row prints, its log line included (QM-102).
pub const FAIL_MAX: usize = 200;

/// The most lines a failing run prints, its last line included (QM-102, owner decision
/// 2026-11-30).
pub const RUN_MAX: usize = 40;

/// The fewest lines a failing row gets when the run is cut: its header, the cut line, its
/// fix line and its log line.
const ROW_MIN: usize = 4;

/// The row of a step the planner skipped or deferred, or `None` for a step that runs and for
/// a removed step, which has only its `GATE-DIFF` row.
#[must_use]
pub fn verdict_row(planned: &PlannedStep) -> Option<Row> {
    let id = &planned.step.id;
    let (kind, lines) = match &planned.verdict {
        Verdict::Run | Verdict::Removed => return None,
        Verdict::Skip(reason) => (RowKind::Skip, vec![reason.clone()]),
        Verdict::Lost(gone) => (
            RowKind::Unknown,
            vec![
                format!("missing step input `{gone}`"),
                format!(
                    "fix: restore the input or get the owner's approval to retire or replace \
                     `{id}` in `harness/gates.toml`"
                ),
            ],
        ),
        Verdict::CiUnavailable => (
            RowKind::Unknown,
            vec![
                "CI unavailable (HARNESS_CI_UNAVAILABLE=1)".to_owned(),
                "fix: restore CI and rerun the check on this commit".to_owned(),
            ],
        ),
        Verdict::Defer => (RowKind::Defer, vec!["runs with --ci".to_owned()]),
    };
    Some(Row {
        report_findings: None,
        did_not_finish: false,
        id: id.clone(),
        kind,
        lines,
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
    }
}

/// The lines `verify` prints for `rows`, and the exit code.
///
/// A run with no failure prints findings and a summary. A failing run prints each `FAIL`
/// and `UNKNOWN` row in full, each cut to [`FAIL_MAX`] lines, and no other row. Past
/// [`RUN_MAX`] lines, `fit` shares the room among the failing rows. The last line counts
/// the rows and names the log folder. A `REPORT` row without findings counts as passed, and
/// `GATE-DIFF` is not counted.
#[must_use]
pub fn render(rows: &[Row], logs: &Path) -> (Vec<String>, ExitCode) {
    let last = last_line(rows, logs);
    if !rows.iter().any(|row| row.kind.fails()) {
        let mut printed: Vec<String> = rows
            .iter()
            .filter(|row| row.lines.len() > 1)
            .flat_map(block)
            .take(PASS_MAX.saturating_sub(1))
            .collect();
        printed.push(last);
        return (printed, ExitCode::Success);
    }
    let blocks: Vec<Vec<String>> = rows
        .iter()
        .filter(|row| row.kind.fails())
        .map(|row| cut(block(row), FAIL_MAX))
        .collect();
    let mut printed = fit(blocks, RUN_MAX.saturating_sub(1), logs);
    printed.push(last);
    (printed, ExitCode::Failed)
}

/// A focused retry can succeed without running the requested step. Put the reasons
/// before its summary. Keep findings first and omit rows that already have details.
pub(crate) fn show_selected_reasons(lines: &mut Vec<String>, rows: &[Row]) {
    before_totals(
        lines,
        rows.iter()
            .filter(|row| {
                matches!(row.kind, RowKind::Skip | RowKind::Defer) && row.lines.len() <= 1
            })
            .map(header),
    );
}

/// Keep findings and the last line. Add optional details only within the pass limit.
pub(crate) fn before_totals(lines: &mut Vec<String>, details: impl Iterator<Item = String>) {
    let room = PASS_MAX.saturating_sub(lines.len());
    let Some(summary) = lines.pop() else {
        return;
    };
    lines.extend(details.take(room));
    lines.push(summary);
}

/// The lines a report pass prints for `rows`, all of them `REPORT` rows, and the exit code.
/// Each row prints its label and summary on one line, until the output holds [`PASS_MAX`]
/// lines. The rows past that are counted on one line, then the last line.
#[must_use]
pub fn render_report(rows: &[Row], logs: &Path) -> (Vec<String>, ExitCode) {
    let room = PASS_MAX.saturating_sub(2);
    let mut printed: Vec<String> = rows.iter().take(room).map(header).collect();
    let left_out = rows.len().saturating_sub(room);
    if left_out > 0 {
        printed.push(format!(
            "... {left_out} more rows left out; the logs hold them"
        ));
    }
    printed.push(last_line(rows, logs));
    let failed = rows.iter().any(|row| row.kind.fails());
    let code = if failed {
        ExitCode::Failed
    } else {
        ExitCode::Success
    };
    (printed, code)
}

/// Every row of the run for the gate record: each row's header, each failing row in full
/// and cut to [`FAIL_MAX`] lines, then the last line. `evidence` copies them to `gate.txt`.
#[must_use]
pub fn record_lines(rows: &[Row], logs: &Path) -> Vec<String> {
    let mut lines = Vec::new();
    for row in rows {
        if row.kind.fails() {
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

/// The failing blocks in at most `room` lines. When they do not fit, one line is kept for a
/// note. The first rows that can each get [`ROW_MIN`] lines share the rest, and [`cut`]
/// keeps each one's header, fix and log lines. The note counts the lines cut and the rows
/// left out, and names the log folder.
fn fit(blocks: Vec<Vec<String>>, room: usize, logs: &Path) -> Vec<String> {
    let total: usize = blocks.iter().map(Vec::len).sum();
    if total <= room {
        return blocks.into_iter().flatten().collect();
    }
    let room = room.saturating_sub(1);
    let shown = blocks.len().min((room / ROW_MIN).max(1));
    let lengths: Vec<usize> = blocks.iter().take(shown).map(Vec::len).collect();
    let shares = shares(&lengths, room);
    let left_out = blocks.len() - shown;
    let mut printed = Vec::new();
    for (block, share) in blocks.into_iter().zip(shares) {
        printed.extend(cut(block, share));
    }
    let cut_count = total.saturating_sub(printed.len());
    let rows = if left_out > 0 {
        format!(" and {left_out} failing rows left out")
    } else {
        String::new()
    };
    printed.push(format!(
        "... {cut_count} lines cut{rows}; the logs in {} hold them",
        logs.display()
    ));
    printed
}

/// Shares `room` lines among blocks of `lengths` lines. A block never gets more than its
/// length. Each round gives every open block an equal part, so a short block leaves its
/// rest to the long ones.
fn shares(lengths: &[usize], room: usize) -> Vec<usize> {
    let mut given = vec![0_usize; lengths.len()];
    let mut left = room;
    loop {
        let open: Vec<usize> = (0..lengths.len())
            .filter(|&index| given[index] < lengths[index])
            .collect();
        if open.is_empty() || left == 0 {
            return given;
        }
        let each = (left / open.len()).max(1);
        for index in open {
            let give = (lengths[index] - given[index]).min(each).min(left);
            given[index] += give;
            left -= give;
        }
    }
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
pub(crate) fn last_line(rows: &[Row], logs: &Path) -> String {
    let count = |kinds: &[RowKind]| rows.iter().filter(|row| kinds.contains(&row.kind)).count();
    let found = |row: &&Row| row.report_findings.is_some_and(|findings| findings > 0);
    let reports = rows.iter().filter(found).count();
    let note = if reports > 0 {
        format!(", {reports} with findings to read")
    } else {
        String::new()
    };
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
