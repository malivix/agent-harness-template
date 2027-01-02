//! The `Shown` type of the `render` module, in its own file (CODE-13): what a run says about one
//! step. The lines of its row are for `gate.json`.

use std::path::Path;

use super::unread::{FIX, grouped, unread_lines};
use super::{
    ENDLESS_HELP, Ending, RowKind, StepEnd, TIMEOUT_HELP, UNKNOWN_FIX, broke, fault_fix, rows_id,
    stage_of, tested, unknown_fix,
};
use crate::checks::CheckOutput;
use crate::config::gates::Action;
use crate::config::quality::Stage;
use crate::engine::answer::Reason;
use crate::message::{Place, Problem, count};
use crate::mutants::{MutantReport, Words};
use crate::parsers::evidence;
use crate::parsers::generic::{self, EXITED};
use crate::record::Finding;
use crate::verify::logs;

/// The most lines of a program that a problem quotes.
const QUOTED: usize = 15;

/// The start of the line that the runner writes into the log of a program that it stopped.
const STOPPED: &str = "--- harness: timeout after ";

/// How many of them belong to the first error, when that is far before the end.
const BELOW: usize = 6;

/// How far back in a log the quoted lines can be.
const LOOKED_AT: usize = 400;

/// Fixes that fit each finding and say nothing about this one. They stay in the records.
const GENERIC: [&str; 2] = [generic::FIX, generic::TEST_FIX];

/// What a run says about one step.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Shown {
    /// A few words for the last line, such as `2 findings`. Empty when there is nothing to say.
    pub result: String,
    /// What is wrong, or what a step found that only reports.
    pub problems: Vec<Problem>,
    /// All that is said about a step that only reports and broke, or about the form of the commits.
    pub line: Option<String>,
    /// More facts about the step.
    pub notes: Vec<String>,
    /// Facts that stand below all problems of the run.
    pub after: Vec<String>,
    /// What to do about all problems.
    pub helps: Vec<String>,
    /// The log, as [`short_path`] gives it.
    pub log: Option<String>,
}

impl Shown {
    /// A row that no step made.
    #[must_use]
    pub fn new(id: &str, result: &str, fact: &str, help: &str) -> Self {
        Self {
            result: result.to_owned(),
            problems: vec![Problem::new(id, fact).help(help)],
            ..Self::default()
        }
    }
}

/// `path` from the folder `.artifacts` on: relative to the repository, as every path on the screen.
#[must_use]
pub fn short_path(path: &Path) -> String {
    let parts: Vec<_> = path.components().collect();
    let start = parts
        .iter()
        .rposition(|part| part.as_os_str() == ".artifacts");
    let own = parts[start.unwrap_or(0)..].iter();
    own.collect::<std::path::PathBuf>().display().to_string()
}

/// Before what to do when the check is wrong about a finding.
const FALSE_ALARM: &str = "if it is a false alarm, ";

/// The problem that `finding` of the step `id` tells.
#[must_use]
pub fn problem_of(id: &str, finding: &Finding) -> Problem {
    let mut fact = finding.message.trim().trim_end_matches('.').to_owned();
    if finding.fix == generic::TEST_FIX
        && let Some((name, _)) = tested::parts(&fact)
    {
        let rest = &fact["test ".len() + name.len()..];
        fact = format!("test `{name}`{rest}");
    }
    let place = finding.path.as_deref();
    let place = place.map(|path| Place {
        columns: finding.columns,
        ..Place::new(path, finding.line)
    });
    let mut problem = Problem::new(id, fact).at(place);
    if let Some((rule, _)) = problem.fact.split_once(": ")
        && rule.starts_with("clippy::")
        && !rule.contains(char::is_whitespace)
    {
        let why = if finding.promoted_warning {
            "; a warning blocks in this check"
        } else {
            ""
        };
        problem.notes.push(format!("rule `{rule}`{why}"));
        problem.fact.replace_range(..rule.len() + 2, "");
    }
    if finding.fix.is_empty() || GENERIC.contains(&finding.fix.as_str()) {
        return problem;
    }
    let (first, alarm) = match finding.fix.split_once("; for a false alarm, ") {
        Some((first, alarm)) => (first, Some(alarm)),
        None => (finding.fix.as_str(), None),
    };
    problem = problem.help(first.trim_end_matches('.'));
    match alarm {
        Some(alarm) => problem.help(format!("{FALSE_ALARM}{alarm}")),
        None => problem,
    }
}

/// The problems that `findings` tell. Several have the same words about a false alarm, so that
/// they can stand there once.
fn problems_of(id: &str, findings: &[&Finding]) -> Vec<Problem> {
    let mut problems: Vec<Problem> = findings.iter().map(|own| problem_of(id, own)).collect();
    if problems.len() > 1 {
        for (problem, finding) in problems.iter_mut().zip(findings) {
            let Some(path) = &finding.path else { continue };
            let path = crate::walk::path_text(path);
            let alarms = problem.helps.iter_mut();
            for help in alarms.filter(|help| help.starts_with(FALSE_ALARM)) {
                *help = help.replace(&*path, "<file>");
            }
        }
    }
    problems
}

/// What the check says beside its findings. The measures say it in the profile.
fn notes_of(end: &StepEnd<'_>, output: &CheckOutput) -> Vec<String> {
    let note = output.note.iter().filter(|_| !is_measures(end));
    note.cloned().collect()
}

/// The words for `findings` in the last line. `examined` counts the tests when each is a failed
/// test.
pub(crate) fn result_of(findings: &[&Finding], examined: u64) -> String {
    let is_test = |one: &&Finding| one.fix == generic::TEST_FIX && one.message.starts_with("test ");
    let number = findings.len();
    let all = usize::try_from(examined).unwrap_or(usize::MAX);
    // A step with one item can be one test, or a run whose tests nobody counted.
    if findings.iter().all(is_test) && all >= number && all > 1 {
        return format!("{number} of {}", count(all, "test"));
    }
    count(number, "finding")
}

/// The line of a step that only reports and gave no report. `log` is where it says more.
pub(super) fn broke_line(why: &str, log: Option<&str>) -> String {
    let log = log.map_or_else(String::new, |log| format!("; log: {log}"));
    format!("broke: {why}; it only reports, so nothing fails{log}")
}

/// What a run says about a broken step that only reports. `failed` is what it would say if
/// the step could fail the run. What the step found before stays.
pub(super) fn broken(failed: Shown) -> Shown {
    let mut problems = failed.problems.into_iter();
    let first = problems.next().unwrap_or_default();
    let why: Vec<&str> = std::iter::once(&first.fact)
        .chain(
            first
                .notes
                .iter()
                .filter(|note| !note.starts_with("full log: ")),
        )
        .map(String::as_str)
        .collect();
    Shown {
        line: Some(broke_line(&why.join("; "), failed.log.as_deref())),
        problems: problems.collect(),
        ..Shown::default()
    }
}

/// What a run says about the form of the commits: one line. The log has the rest.
fn of_commits(end: &StepEnd<'_>, output: &CheckOutput) -> Shown {
    let line = output.findings.first().map(|first| {
        let number = output.findings.len();
        let first = first.message.trim_end_matches('.');
        if number == 1 {
            return format!("{first}; this blocks nothing");
        }
        let log = short_path(end.log);
        format!("{number} to correct, first: {first}; this blocks nothing; all: {log}")
    });
    Shown {
        line,
        ..Shown::default()
    }
}

/// What a run says about the changes that it tried. The file beside the log has all of them.
pub(crate) fn of_mutants(own: Words, log: &Path) -> Shown {
    if own.survived == 0 {
        let notes = std::iter::once(own.summary).chain(own.notes);
        return Shown {
            notes: notes.collect(),
            ..Shown::default()
        };
    }
    Shown {
        result: format!("{} not noticed", own.survived),
        problems: own.problems,
        line: Some(own.summary),
        after: own.notes,
        log: Some(short_path(&log.with_file_name(MutantReport::FILE))),
        ..Shown::default()
    }
}

pub(super) fn shown(end: &StepEnd<'_>, kind: RowKind, incomplete: Option<&str>) -> Shown {
    let mut shown = of_ending(end, kind, incomplete);
    if !shown.problems.is_empty() {
        shown.log = Some(short_path(end.log));
    }
    shown
}

fn one(result: &str, problem: Problem) -> Shown {
    Shown {
        result: result.to_owned(),
        problems: vec![problem],
        ..Shown::default()
    }
}

fn of_ending(end: &StepEnd<'_>, kind: RowKind, incomplete: Option<&str>) -> Shown {
    let new = |fact: String| Problem::new(&end.step.id, fact);
    match end.ending {
        Ending::Fault(text) => {
            let fix = fault_fix(end.step);
            let help = fix.strip_prefix("fix: ").unwrap_or(&fix);
            one("did not start", new(text.clone()).help(help))
        }
        Ending::DeadlineBeforeStart { limit } => {
            let limit = limit.as_secs();
            let fact = format!("did not start: the run reached its time limit of {limit} s before");
            let help = "see in timing.json of this run which checks took long";
            one("did not start", new(fact).help(help))
        }
        Ending::TimedOut { limit, seen } => {
            let fact = format!("stopped at its time limit of {} s", limit.as_secs());
            let (mut problem, result) = tested::stopped(new(fact), *limit, seen);
            let is_known = !problem.lists.is_empty();
            problem = with_log(end, problem);
            if is_known {
                // The lists say it better than the last lines.
                problem.quote.clear();
            }
            let help = if seen.open.is_empty() {
                TIMEOUT_HELP
            } else {
                ENDLESS_HELP
            };
            one(&result, problem.help(help))
        }
        Ending::Exited {
            parsed: Err(text), ..
        } => {
            let fact = format!("no result: its output cannot be read: {text}");
            let help = "compare the version of the tool with harness/tools.toml";
            one("no result", with_log(end, new(fact)).help(help))
        }
        Ending::Exited {
            status,
            signal,
            parsed: Ok(output),
        } => of_output(end, kind, (Exit(*status, *signal), incomplete), output),
        Ending::Checked(output) => of_output(end, kind, (Exit(Some(0), None), incomplete), output),
    }
}

/// The exit code of a program and the signal that ended it.
#[derive(Clone, Copy)]
struct Exit(Option<i32>, Option<i32>);

impl Exit {
    /// The words for a program that a signal ended.
    fn signal(self) -> Option<String> {
        let Self(None, signal) = self else {
            return None;
        };
        Some(signal.map_or_else(|| "a signal".to_owned(), evidence::named_signal))
    }
}

fn of_output(
    end: &StepEnd<'_>,
    kind: RowKind,
    (exit, incomplete): (Exit, Option<&str>),
    output: &CheckOutput,
) -> Shown {
    let id = end.step.id.as_str();
    if matches!(&end.step.action, Action::Check(check) if check == crate::checks::commits::ID) {
        return of_commits(end, output);
    }
    let all: Vec<&Finding> = output.findings.iter().collect();
    match kind {
        RowKind::Fail => {
            let gates = |one: &&Finding| {
                stage_of(end.quality, rows_id(end), &one.qm) == Some(Stage::Gate)
                    || end.step.report_only
            };
            let gating: Vec<&Finding> = all.into_iter().filter(gates).collect();
            let is_ended = gating.iter().all(|finding| only_ended(finding));
            if is_ended && matches!(end.step.action, Action::Program { .. }) {
                return ended(end, exit, gating.first().copied(), output);
            }
            let result = result_of(&gating, output.examined);
            let mut notes = notes_of(end, output);
            if let Some(signal) = exit.signal() {
                notes.push(format!("`{}` was stopped by {signal}", program(end)));
            }
            let mut problems = match tested::many(id, &gating, &result) {
                Some(many) => vec![many.note(format!("full log: {}", short_path(end.log)))],
                None => problems_of(id, &gating),
            };
            if says_no_reason(end, &gating)
                && let Some(last) = problems.pop()
            {
                problems.push(with_log(end, last));
            }
            Shown {
                result,
                problems,
                notes,
                ..Shown::default()
            }
        }
        RowKind::Unknown => no_result(end, incomplete, output),
        RowKind::Pass | RowKind::Report => {
            let mut problems = problems_of(id, &all);
            let mut result = result_of(&all, output.examined);
            if kind == RowKind::Report && broke(end, output) {
                "did not finish".clone_into(&mut result);
                for problem in &mut problems {
                    let cause = problem.fact.replacen(EXITED, "it ended with exit code ", 1);
                    problem.fact = format!("did not finish, so it checked nothing: {cause}");
                }
                let last = problems.pop();
                let log = format!("full log: {}", short_path(end.log));
                problems.extend(last.map(|problem| problem.note(log)));
            } else if output.missed() > 0 && output.expected != Some(0) && !is_measures(end) {
                problems.push(incomplete_report(end, output, &mut result));
            } else if all.is_empty() {
                result.clear();
            }
            Shown {
                result,
                problems,
                notes: notes_of(end, output),
                ..Shown::default()
            }
        }
        RowKind::Missing | RowKind::Defer | RowKind::Skip | RowKind::GateDiff => Shown::default(),
    }
}

/// The step `measures` says in its own words what it did not read.
fn is_measures(end: &StepEnd<'_>) -> bool {
    matches!(&end.step.action, Action::Check(id) if id == crate::checks::measures::ID)
}

fn comparison(end: &StepEnd<'_>) -> Option<&'static str> {
    if !end.step.parse.asks_adapter(&end.step.id) {
        return None;
    }
    match crate::config::gates::adapter_of(&end.step.action)?.name() {
        "licences" => Some("licence"),
        "builds" => Some("build"),
        _ => None,
    }
}
fn comparison_problem(end: &StepEnd<'_>, output: &CheckOutput, what: &str) -> Problem {
    let mut problem = Problem::new(&end.step.id, format!("{what} comparison unavailable"));
    problem.notes = unread_lines(output);
    problem
        .notes
        .push(format!("full log: {}", short_path(end.log)));
    let has = |reason| output.unread.iter().any(|gap| gap.reason == reason);
    let help = if what == "build" {
        if has(Reason::NothingDeclared) {
            "check the build target, byte budget or script allowance in harness/declared.toml at each merge base"
        } else if has(Reason::UnclearLink) {
            "compare the compiler, compressor, options, target, format and limits at every merge base"
        } else if has(Reason::OtherTree) {
            "use a clean checkout of the commit that supplied the artifacts"
        } else {
            "check the compiler, build report and final files for the current commit and every merge base"
        }
    } else if has(Reason::NothingDeclared) {
        "check licence_allow in harness/declared.toml at each merge base"
    } else if has(Reason::ItemLeftOut) {
        "check the package metadata and run licence_report.py again"
    } else if has(Reason::UnclearLink) {
        "check the package sources, paths and licence policy at each merge base"
    } else {
        "check the locked versions and run licence_report.py for the current commit and base"
    };
    problem.help(help)
}

fn incomplete_report(end: &StepEnd<'_>, output: &CheckOutput, result: &mut String) -> Problem {
    if let Some(what) = comparison(end) {
        if output.findings.is_empty() {
            result.clear();
        } else {
            result.push_str(", ");
        }
        result.push_str(what);
        result.push_str(" comparison incomplete");
        return comparison_problem(end, output, what);
    }
    let missing = output
        .unread
        .iter()
        .filter(|gap| gap.reason == Reason::NoEligibleRelease)
        .count();
    if missing == 0 {
        result.push_str(", not all read");
        return unread(end, output);
    }
    if output.findings.is_empty() {
        result.clear();
    } else {
        result.push_str(", ");
    }
    result.push_str("release comparison unavailable");
    let reason = Reason::NoEligibleRelease.text();
    let mut problem = if missing as u64 == output.missed() {
        let mut only = Problem::new(&end.step.id, reason);
        only.notes = unread_lines(output)
            .into_iter()
            .map(|line| line.replacen(reason, "affected", 1))
            .collect();
        only
    } else {
        let mut mixed = Problem::new(&end.step.id, "some comparisons are unavailable");
        mixed.notes = unread_lines(output);
        mixed
    };
    problem
        .notes
        .push(format!("full log: {}", short_path(end.log)));
    problem.help("check the listed reasons and compare again with a current list once a stable release qualifies")
}

fn unread(end: &StepEnd<'_>, output: &CheckOutput) -> Problem {
    if let Some(what) = comparison(end) {
        return comparison_problem(end, output, what);
    }
    let all = output.examined.saturating_add(output.missed());
    let all = usize::try_from(all).unwrap_or(usize::MAX);
    let fact = format!(
        "{} of {} {} not read",
        grouped(output.missed()),
        count(all, "file"),
        if output.missed() == 1 { "was" } else { "were" }
    );
    let mut problem = Problem::new(&end.step.id, fact);
    problem.notes = unread_lines(output);
    let problem = problem.note(format!("full log: {}", short_path(end.log)));
    // An adapter without any answer has no report to read.
    let is_empty = output.examined == 0 && end.step.parse.asks_adapter(&end.step.id);
    let fix = if is_empty {
        unknown_fix(end)
    } else {
        FIX.to_owned()
    };
    problem.help(fix.strip_prefix("fix: ").unwrap_or(&fix))
}

/// True for a finding that says no more than that the program ended with a fault.
fn only_ended(finding: &Finding) -> bool {
    let is_line = finding.message.starts_with("error") && finding.fix == generic::TEST_FIX;
    finding.path.is_none() && (finding.message.starts_with(EXITED) || is_line)
}

/// True when the findings are only names that the `pattern` of a step found, such as those of the
/// failed tests of a runner that no reader knows. The output says why they failed.
fn says_no_reason(end: &StepEnd<'_>, findings: &[&Finding]) -> bool {
    let is_name = |one: &&Finding| one.path.is_none() && one.fix == generic::FIX;
    matches!(end.step.action, Action::Program { .. }) && findings.iter().all(is_name)
}

/// The program failed, and nobody can say more than what it printed.
fn ended(end: &StepEnd<'_>, exit: Exit, finding: Option<&Finding>, output: &CheckOutput) -> Shown {
    let program = program(end);
    let (fact, result) = match exit.0 {
        Some(0) => (format!("`{program}` ended with exit code 0"), String::new()),
        Some(code) => (
            format!("`{program}` ended with exit code {code}"),
            format!("exit code {code}"),
        ),
        None => {
            let signal = exit.signal().unwrap_or_default();
            let fact = format!("was stopped by {signal}");
            (format!("`{program}` {fact}"), fact.replacen("was ", "", 1))
        }
    };
    let mut problem = with_log(end, Problem::new(&end.step.id, fact));
    let cause = finding.map(|own| own.message.as_str());
    let cause = cause.map(|text| match text.strip_prefix(EXITED) {
        Some(rest) => rest.split_once(": ").map_or("", |(_, why)| why),
        None => text,
    });
    if let Some(cause) = cause.filter(|own| !own.is_empty())
        && !problem.quote.iter().any(|line| line.contains(cause))
    {
        problem.quote = with_cause(&said(end), cause);
    }
    if let Some(signal) = exit.0.and_then(evidence::of_exit_code) {
        let why = format!("a shell ends with this code when {signal} stopped its program");
        problem = problem.note(why);
    }
    if problem.quote.is_empty() && cause == Some("") {
        problem = problem.note("it printed nothing");
    }
    problem.notes.extend(output.note.clone());
    one(&result, problem)
}

fn no_result(end: &StepEnd<'_>, incomplete: Option<&str>, output: &CheckOutput) -> Shown {
    let id = end.step.id.as_str();
    let new = |fact: String| Problem::new(id, fact);
    let is_unrowed = |one: &&Finding| stage_of(end.quality, rows_id(end), &one.qm).is_none();
    if let Some(finding) = output.findings.iter().find(is_unrowed) {
        let qm = &finding.qm;
        let fact = format!("no result: harness/quality.toml has no row `{qm}` for this check");
        let help = format!(
            "add the row, or correct `measure` of the check: {}",
            finding.message
        );
        return one("no result", new(fact).help(help));
    }
    let all: Vec<&Finding> = output.findings.iter().collect();
    let found = problems_of(id, &all);
    let first = if output.missed() > 0 && (output.examined > 0 || !is_measures(end)) {
        let mut problem = unread(end, output);
        problem.fact = format!("no result: {}", problem.fact);
        problem.notes.extend(notes_of(end, output));
        problem
    } else if let Some(reason) = incomplete {
        let mut problem = new(format!("no result: {reason}"));
        problem.notes = notes_of(end, output);
        problem.help("restore what is missing, then run it again")
    } else {
        nothing(end, output)
    };
    Shown {
        result: "no result".to_owned(),
        problems: std::iter::once(first).chain(found).collect(),
        ..Shown::default()
    }
}

/// The step ended well and checked nothing.
fn nothing(end: &StepEnd<'_>, output: &CheckOutput) -> Problem {
    let fix = unknown_fix(end);
    let help = match fix.strip_prefix("fix: ") {
        Some(_) if fix == UNKNOWN_FIX => "see in the log whether its tool ran and found files",
        Some(fix) => fix,
        None => &fix,
    };
    let mut fact = "no result: it checked nothing".to_owned();
    let mut problem = Problem::default();
    if let Action::Program { program, args } = &end.step.action {
        if crate::parsers::own_report(&end.step.id, &end.step.parse).is_some() {
            fact = format!("no result: `{program}` ended with exit code 0, but {NO_REPORT}");
        }
        let words = std::iter::once(program).chain(args);
        let words: Vec<String> = words.map(|word| quoted(word)).collect();
        problem = problem.note(format!("the command was: {}", words.join(" ")));
        match &evidence(end)[..] {
            [] => {}
            [line] => problem = problem.note(format!("it printed: {line}")),
            lines => problem.quote = lines.to_vec(),
        }
    }
    problem.check = Some(end.step.id.clone());
    problem.fact = fact;
    problem.notes.extend(output.note.clone());
    problem.notes.extend(unread_lines(output));
    problem.help(help)
}

/// What a step with a report says when none can be read.
pub(crate) const NO_REPORT: &str = "wrote no test report that can be read";

/// A word of a command as one would type it.
fn quoted(word: &str) -> String {
    if word.is_empty() || word.contains(char::is_whitespace) {
        format!("\"{word}\"")
    } else {
        word.to_owned()
    }
}

fn program<'a>(end: &'a StepEnd<'_>) -> &'a str {
    match &end.step.action {
        Action::Program { program, .. } => program,
        Action::Check(id) => id,
    }
}

/// `problem` with the end of the log and its place.
fn with_log(end: &StepEnd<'_>, mut problem: Problem) -> Problem {
    problem.quote = evidence(end);
    problem.note(format!("full log: {}", short_path(end.log)))
}

/// The last lines of a log that say something about a failure. Without a tail the step keeps its
/// output to itself: it can hold what only its report may show.
fn evidence(end: &StepEnd<'_>) -> Vec<String> {
    last(&said(end), QUOTED).to_vec()
}

/// The last `most` of `lines`.
fn last(lines: &[String], most: usize) -> &[String] {
    &lines[lines.len().saturating_sub(most)..]
}

/// The line `cause`, which stands far before the end of `lines`, with those below it: a compiler
/// says there where the error is. Then the end.
fn with_cause(lines: &[String], cause: &str) -> Vec<String> {
    let at = lines.iter().position(|line| line.contains(cause));
    let first = match at {
        Some(at) => lines[at..].iter().take(BELOW).cloned().collect(),
        None => vec![cause.to_owned()],
    };
    let end = last(lines, QUOTED - first.len());
    let gap = end.first().map(|_| "...".to_owned());
    first
        .into_iter()
        .chain(gap)
        .chain(end.iter().cloned())
        .collect()
}

/// The lines at the end of a log that say something about a failure.
fn said(end: &StepEnd<'_>) -> Vec<String> {
    if end.tail.is_empty() || end.step.parse.asks_adapter(&end.step.id) {
        return Vec::new();
    }
    let mut lines = if end.log.is_file() {
        logs::read_tail(end.log, LOOKED_AT)
    } else {
        end.tail.to_vec()
    };
    // The runner writes below the output of a stopped program how it stopped it.
    if matches!(end.ending, Ending::TimedOut { .. })
        && let Some(at) = lines.iter().rposition(|line| line.starts_with(STOPPED))
    {
        lines.truncate(at);
    }
    lines
        .into_iter()
        .filter(|line| !is_progress(line))
        .collect()
}

/// True for a test that passed, a step of a build, an empty line and the runner's own marks.
fn is_progress(line: &str) -> bool {
    const STARTS: [&str; 11] = [
        "PASS ",
        "PASS [",
        "ok ",
        "✓ ",
        "✔ ",
        "Compiling ",
        "Checking ",
        "Finished ",
        "Running ",
        "Downloaded ",
        "Blocking ",
    ];
    let text = line.trim();
    text.is_empty()
        || (text.starts_with("test ") && text.ends_with("... ok"))
        || STARTS.iter().any(|start| text.starts_with(start))
        || (text.starts_with("--- ") && text.ends_with("---"))
}
