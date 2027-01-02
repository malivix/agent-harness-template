//! The parser of each program step, by step ID (HAR-11).
//!
//! Each parser reads one tool's output and returns the step's [`CheckOutput`]. Output that a
//! parser cannot read gives `examined = 0`, so the step prints `UNKNOWN` (HAR-09). A run that
//! exits non-zero with no parsed finding gets one finding: the first error line the tool
//! printed.
//!
//! [`CheckOutput`]: crate::checks::CheckOutput

pub mod clippy;
pub mod deps_policy;
pub mod diff_coverage;
pub mod doctest;
pub mod evidence;
pub mod facts;
pub mod fmt;
pub mod generic;
mod old_report;
mod svelte;
pub mod test;
pub mod test_output;

use std::path::{Path, PathBuf};

pub use old_report::OldReport;

use crate::checks::{ParseContext, ParserFn, ProgramOutput};
use crate::config::gates::ParseSpec;
use crate::exit::HarnessError;
use crate::record::Finding;

/// The language-neutral parsers a step names with `parser = "..."` (design D-5). Each needs
/// the step's `measure`.
pub const GENERIC: &[&str] = &[
    "exit-code",
    "junit",
    "sarif",
    "lines",
    "test-output",
    "facts",
];

/// Every program-step parser, keyed by parser name: the step's `parser`, else its step ID. A
/// program step with no row here is a config error.
pub const PARSERS: &[(&str, ParserFn)] = &[
    ("exit-code", generic::exit_code),
    ("junit", generic::junit),
    ("sarif", generic::sarif),
    ("lines", generic::lines),
    ("test-output", test_output::parse),
    ("facts", facts::parse),
    ("svelte-check", |output, _| Ok(svelte::parse(output))),
    ("fmt", fmt::parse),
    ("clippy", clippy::parse),
    ("test", test::parse),
    // The full tier's workspace run of the same nextest command (QM-38).
    ("test-all", test::parse),
    ("doctest", doctest::parse),
    ("deps-policy", deps_policy::parse),
    ("diff-coverage", diff_coverage::parse),
];

/// The fix line of the `UNKNOWN` row of a step whose parser examined nothing, for the steps
/// whose usual cause is known.
pub const EMPTY_FIXES: &[(&str, &str)] = &[
    ("test", test::REPORT_FIX),
    ("test-all", test::REPORT_FIX),
    (
        "facts",
        "the adapter could read no report. Start the tool that writes it in a step before this \
         one, and check the paths in `reports`",
    ),
    (
        "junit",
        "write a fresh JUnit file without links. Check the path, test results and suite failure and error counts",
    ),
    (
        "svelte-check",
        "check the config and the final file count in the svelte-check machine log",
    ),
    (
        "doctest",
        "add a doc example to a public item of the changed crate; if it has one, the output was \
         cut, so read the log",
    ),
    (
        "test-output",
        "the test command ran no test: add one, or turn on the skipped ones",
    ),
];

/// The program steps whose parser reads the merge base itself, such as `diff-coverage`, which
/// reads `git diff <merge-base>`. With no merge base the planner skips them.
pub const MERGE_BASE_STEPS: &[&str] = &["diff-coverage"];

/// True when the parser of the program step `id` needs a merge base ([`MERGE_BASE_STEPS`]).
#[must_use]
pub fn needs_merge_base(id: &str) -> bool {
    MERGE_BASE_STEPS.contains(&id)
}

/// The fix line of the `UNKNOWN` row of the step `id`, when [`EMPTY_FIXES`] names one.
#[must_use]
pub fn empty_fix(id: &str) -> Option<&'static str> {
    EMPTY_FIXES
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, fix)| *fix)
}

/// pytest's exit code when it collected no test.
const PYTEST_NONE: i32 = 5;

/// The files that hold the tests of a runner in JavaScript or TypeScript.
pub(crate) const SCRIPTS: &[&str] = &["js", "jsx", "mjs", "cjs", "ts", "tsx", "mts", "cts"];

/// When the runner behind `parser` says, in its own way, that it found no test to run: the
/// extensions of the files that it takes tests from.
#[must_use]
pub fn ran_no_test(parser: &str, output: &ProgramOutput) -> Option<&'static [&'static str]> {
    let says = |start: &str| {
        let text = String::from_utf8_lossy(&output.stdout);
        text.lines()
            .any(|line| line.trim_matches(['=', ' ']).starts_with(start))
    };
    match (parser, output.status) {
        ("test" | "test-all", Some(test::NO_TESTS_RUN)) => Some(&["rs"]),
        ("junit", Some(PYTEST_NONE)) if says("no tests ran") => Some(&["py"]),
        // The last line of `gotestsum`.
        ("junit", Some(0)) if says("DONE 0 tests") => Some(&["go"]),
        ("test-output", _) if test_output::ran_none(output) => Some(SCRIPTS),
        _ => None,
    }
}

/// The report that the program of the step `id` writes at a fixed place below the root. `None` when
/// its parser reads the output, or a file that only this run has.
#[must_use]
pub fn own_report<'a>(id: &'a str, spec: &'a ParseSpec) -> Option<&'a str> {
    let is_nextest = matches!(spec.parser_of(id), "test" | "test-all") && spec.nextest.is_none();
    let fixed = is_nextest.then_some(test::REPORT);
    spec.report.as_deref().or(fixed)
}

/// The text of the report, when the program of this step wrote it.
///
/// Its findings go into the step record, so a tracked link must not lead out of the project.
pub(crate) fn new_report(
    context: &ParseContext<'_>,
    report: &str,
) -> Result<Option<String>, HarnessError> {
    crate::own_paths::check_link(context.root, report)?;
    if is_old(context, report) {
        return Ok(None);
    }
    Ok(std::fs::read_to_string(context.root.join(report)).ok())
}

/// Says that `report` was not read because the program left the old one there, or a broken one.
/// When the program did not fail, the missing result already says that the report is broken.
pub(crate) fn unread_note(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
    report: Option<&str>,
) -> Option<String> {
    let report = report?;
    let has_failed = output.status != Some(0);
    let why = if is_old(context, report) {
        "older than this check"
    } else if has_failed && context.root.join(report).is_file() {
        "incomplete or contradicts itself"
    } else {
        return None;
    };
    let short = Path::new(report).strip_prefix(context.root);
    let short = short.unwrap_or_else(|_| Path::new(report)).display();
    Some(format!("`{short}` is {why}, so it was not read"))
}

fn is_old(context: &ParseContext<'_>, report: &str) -> bool {
    let path = context.root.join(report);
    context.old.is_some_and(|old| old.is_still_at(&path))
}

/// The parser of the step `id` in `table`.
#[must_use]
pub fn find_in(table: &[(&str, ParserFn)], id: &str) -> Option<ParserFn> {
    table
        .iter()
        .find(|(name, _)| *name == id)
        .map(|(_, parser)| *parser)
}

/// The finding of a run that exited non-zero with no parsed finding: the first line of
/// stderr, then of stdout, that starts with `error`. `None` for a zero exit, a signal, a run
/// that has findings already, or output with no error line.
pub(crate) fn exit_finding(
    output: &ProgramOutput,
    found: &[Finding],
    qm: &str,
    fix: &str,
) -> Option<Finding> {
    let failed = output.status.is_some_and(|code| code != 0);
    if !failed || !found.is_empty() {
        return None;
    }
    let line = [&output.stderr, &output.stdout]
        .into_iter()
        .find_map(|stream| {
            String::from_utf8_lossy(stream)
                .lines()
                .map(str::trim)
                .find(|line| line.starts_with("error"))
                .map(str::to_owned)
        })?;
    Some(Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: qm.to_owned(),
        path: None,
        line: None,
        value: None,
        limit: None,
        message: line,
        fix: fix.to_owned(),
    })
}

/// A tool's half-open range on one line, as inclusive columns for the terminal.
/// For a multi-line range point to the first character only.
fn columns(location: &serde_json::Value, keys: [&str; 4]) -> Option<(u32, u32)> {
    let [line, last_line, start, end] = keys;
    let number = |key: &str| u32::try_from(location.get(key)?.as_u64()?).ok();
    let first = number(start).filter(|column| *column > 0)?;
    let last = match number(end) {
        Some(right) if number(last_line).is_none() || number(last_line) == number(line) => {
            if right < first {
                return None;
            }
            right.saturating_sub(1).max(first)
        }
        _ => first,
    };
    Some((first, last))
}

/// `path` relative to `root` when it sits under it, else `path` as the tool printed it.
pub(crate) fn relative(root: &Path, path: &str) -> PathBuf {
    let path = Path::new(path);
    path.strip_prefix(root).unwrap_or(path).to_path_buf()
}

/// Helpers for the parser tests.
#[cfg(test)]
pub(crate) mod sample {
    use std::path::Path;
    use std::time::SystemTime;

    use crate::checks::{ParseContext, ProgramOutput};

    /// A program output with the exit status `status`.
    pub(crate) fn output(status: i32, stdout: &[u8], stderr: &[u8]) -> ProgramOutput {
        ProgramOutput {
            status: Some(status),
            signal: None,
            stdout: stdout.to_vec(),
            stderr: stderr.to_vec(),
        }
    }

    /// A context for a step in `root` that started now.
    pub(crate) fn context(root: &Path) -> ParseContext<'_> {
        static NONE: crate::config::gates::ParseSpec = crate::config::gates::ParseSpec::NONE;
        ParseContext {
            spec: &NONE,
            root,
            folder: root,
            started: SystemTime::now(),
            old: None,
            merge_base: None,
            question: None,
        }
    }

    /// The first half of `text`, which cuts a record in the middle.
    pub(crate) fn cut(text: &[u8]) -> Vec<u8> {
        text[..text.len() / 2].to_vec()
    }
}
