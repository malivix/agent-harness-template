//! The `diff-coverage` step parser (QM-52), for `cargo llvm-cov --json`.
//!
//! cargo-llvm-cov prints the LLVM coverage export to stdout when `--json` has no
//! `--output-path`, and the test run's output goes to stderr. The export is
//! `llvm.coverage.json.export`: each file of `data[].files[]` has its `filename` and its
//! `segments`, each `[line, column, count, has_count, is_region_entry, is_gap_region]`.
//!
//! A line's state follows LLVM's own line coverage (`LineCoverageStats`). A line is mapped when
//! the segment open at its start has a count, or a region with a count starts on it, unless a
//! skipped region starts it. Its count is the highest of the open segment and the regions that
//! start on it. A mapped line with count 0 is not covered. An unmapped line is left out, as
//! the QM-52 formula says.
//!
//! The changed lines are the added and removed lines of `git diff <merge-base>`, the working
//! tree against the merge base, in `.rs` files under a `src` folder. Only tracked files count:
//! a new file that git does not track yet is not in the diff. `examined` is the count of the
//! changed lines, so a change that only removes lines still examines them. A removed line has
//! no coverage to read.
//!
//! The findings, all on QM-52 and never failing the run, since the step is `report_only`:
//!
//! - an added line that is mapped and not covered;
//! - a source file with added lines that the export does not hold, `no coverage data`;
//! - one summary with no path, whose `value` gives the covered, executable and unmapped counts
//!   of the added lines.
//!
//! With no merge base there is no change set to read, and `examined = 0`.
//!
//! A run whose toolchain lacks the `llvm-tools` component is an environment error that names
//! the install command. The step sets `CARGO_LLVM_COV_SETUP=no`, so cargo-llvm-cov stops with
//! that error instead of installing the component itself.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde_json::Value;

use crate::checks::{CheckOutput, ParseContext, ProgramOutput};
use crate::exit::HarnessError;
use crate::git;
use crate::parsers::{exit_finding, relative};
use crate::record::Finding;

/// The measure of the step.
const QM: &str = "QM-52";

/// The fix line of a changed line with no coverage.
const FIX: &str = "add a test that runs the changed line";

/// The fix line of a changed file that the export does not hold.
const MISSING_FIX: &str = "add a test that builds and runs the file's crate";

/// The message of the summary finding.
const SUMMARY: &str = "diff coverage of the added lines";

/// The fix line of the summary finding.
const SUMMARY_FIX: &str = "read the line findings for what to cover";

/// The QM-52 threshold, shown on the summary.
const LIMIT: &str = "90 percent";

/// The fix line of a run that failed before it wrote the export.
const RUN_FIX: &str = "fix the build or the failing test; the log names it";

/// The `type` of an LLVM coverage export.
const EXPORT_TYPE: &str = "llvm.coverage.json.export";

/// The text cargo-llvm-cov prints when the toolchain has no `llvm-tools` component.
const NO_TOOLS: &str = "failed to find llvm-tools";

/// The install command when the error line names none.
const TOOLS_INSTALL: &str = "rustup component add llvm-tools";

/// One coverage segment of a file.
#[derive(Clone, Copy, Debug)]
struct Segment {
    line: u32,
    column: u32,
    /// The execution count, `None` for a segment with no count.
    count: Option<u64>,
    entry: bool,
    gap: bool,
}

/// Reads the coverage export and the changed lines.
///
/// # Errors
///
/// Returns [`HarnessError::Environment`] when the toolchain has no `llvm-tools` component, and
/// the error of git when the diff cannot be read.
pub fn parse(
    output: &ProgramOutput,
    context: &ParseContext<'_>,
) -> Result<CheckOutput, HarnessError> {
    if let Some(line) = missing_tools(&output.stderr) {
        let install = line
            .split('`')
            .nth(1)
            .map_or_else(|| TOOLS_INSTALL.to_owned(), str::to_owned);
        return Err(HarnessError::Environment {
            what: line,
            install,
        });
    }
    let files = coverage(&output.stdout, context.root);
    let (Some(files), Some(base)) = (files, context.merge_base) else {
        return Ok(CheckOutput {
            examined: 0,
            findings: exit_finding(output, &[], QM, RUN_FIX).into_iter().collect(),
            ..CheckOutput::default()
        });
    };
    let changes = changed_lines(&git::diff(context.root, base)?);
    let mut parsed = judge(&changes, &files);
    let extra = exit_finding(output, &parsed.findings, QM, RUN_FIX);
    parsed.findings.extend(extra);
    Ok(parsed)
}

/// The stderr line that says the `llvm-tools` component is missing.
fn missing_tools(stderr: &[u8]) -> Option<String> {
    String::from_utf8_lossy(stderr)
        .lines()
        .find(|line| line.contains(NO_TOOLS))
        .map(|line| line.trim().to_owned())
}

/// The count of changed lines, the findings of the added lines and the summary.
fn judge(changes: &Changes, files: &BTreeMap<PathBuf, Vec<Segment>>) -> CheckOutput {
    let mut output = CheckOutput {
        examined: changes.removed,
        findings: Vec::new(),
        ..CheckOutput::default()
    };
    let (mut covered_lines, mut executable, mut unmapped) = (0_u64, 0_u64, 0_u64);
    for (path, lines) in &changes.added {
        output.examined = output.examined.saturating_add(count(lines.len()));
        let Some(segments) = files.get(path) else {
            unmapped = unmapped.saturating_add(count(lines.len()));
            output.findings.push(finding(
                Some(path),
                lines.first().copied(),
                "no coverage data: the export holds no entry for this changed file",
                MISSING_FIX,
            ));
            continue;
        };
        for line in lines {
            match covered(segments, *line) {
                None => unmapped = unmapped.saturating_add(1),
                Some(true) => {
                    executable = executable.saturating_add(1);
                    covered_lines = covered_lines.saturating_add(1);
                }
                Some(false) => {
                    executable = executable.saturating_add(1);
                    output.findings.push(finding(
                        Some(path),
                        Some(*line),
                        "the changed line has no coverage",
                        FIX,
                    ));
                }
            }
        }
    }
    let mut summary = finding(None, None, SUMMARY, SUMMARY_FIX);
    summary.value = Some(format!(
        "{covered_lines} covered of {executable} executable changed lines; {unmapped} unmapped"
    ));
    summary.limit = Some(LIMIT.to_owned());
    output.findings.push(summary);
    output
}

/// A finding of the step.
fn finding(path: Option<&Path>, line: Option<u32>, message: &str, fix: &str) -> Finding {
    Finding {
        promoted_warning: false,
        test_id: None,
        columns: None,
        qm: QM.to_owned(),
        path: path.map(Path::to_path_buf),
        line,
        value: None,
        limit: None,
        message: message.to_owned(),
        fix: fix.to_owned(),
    }
}

/// A length as a count.
fn count(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

/// The segments of each file of the export, by path relative to `root`, sorted by place.
/// `None` for output that is not a whole export.
fn coverage(stdout: &[u8], root: &Path) -> Option<BTreeMap<PathBuf, Vec<Segment>>> {
    let value: Value = serde_json::from_slice(stdout).ok()?;
    if value.get("type")?.as_str()? != EXPORT_TYPE {
        return None;
    }
    let mut files: BTreeMap<PathBuf, Vec<Segment>> = BTreeMap::new();
    for data in value.get("data")?.as_array()? {
        for file in data.get("files")?.as_array()? {
            let name = file.get("filename")?.as_str()?;
            let segments = file
                .get("segments")?
                .as_array()?
                .iter()
                .map(segment)
                .collect::<Option<Vec<_>>>()?;
            files
                .entry(relative(root, name))
                .or_default()
                .extend(segments);
        }
    }
    for segments in files.values_mut() {
        segments.sort_by_key(|segment| (segment.line, segment.column));
    }
    Some(files)
}

/// One segment array. The gap flag is absent in older exports and then false.
fn segment(value: &Value) -> Option<Segment> {
    let parts = value.as_array()?;
    let number = |index: usize| parts.get(index).and_then(Value::as_u64);
    let flag = |index: usize| parts.get(index).and_then(Value::as_bool);
    Some(Segment {
        line: u32::try_from(number(0)?).ok()?,
        column: u32::try_from(number(1)?).ok()?,
        count: flag(3)?.then_some(number(2)?),
        entry: flag(4)?,
        gap: parts.get(5).map_or(Some(false), Value::as_bool)?,
    })
}

/// Whether `line` is covered: `None` for an unmapped line. `segments` are sorted by place.
fn covered(segments: &[Segment], line: u32) -> Option<bool> {
    let start = segments.partition_point(|segment| segment.line < line);
    let end = segments.partition_point(|segment| segment.line <= line);
    let wrapped = start.checked_sub(1).and_then(|index| segments.get(index));
    let on_line = segments.get(start..end).unwrap_or_default();
    let is_start = |segment: &&Segment| !segment.gap && segment.count.is_some() && segment.entry;
    let skipped = on_line
        .first()
        .is_some_and(|segment| segment.count.is_none() && segment.entry);
    let starts = on_line.iter().filter(is_start).count();
    if skipped || !(wrapped.is_some_and(|segment| segment.count.is_some()) || starts > 0) {
        return None;
    }
    let count = on_line
        .iter()
        .filter(is_start)
        .filter_map(|segment| segment.count)
        .chain(wrapped.and_then(|segment| segment.count))
        .max()
        .unwrap_or(0);
    Some(count > 0)
}

/// The changed lines of a unified diff in `.rs` files under a `src` folder.
#[derive(Debug, Default)]
struct Changes {
    /// The added lines, by new path.
    added: BTreeMap<PathBuf, Vec<u32>>,
    /// The count of removed lines.
    removed: u64,
}

/// The changed lines of a unified diff. A file counts when its old or its new path is a
/// source file, so a deleted file counts too.
fn changed_lines(diff: &str) -> Changes {
    let mut found = Changes::default();
    let (mut old, mut new): (Option<PathBuf>, Option<PathBuf>) = (None, None);
    let mut next: Option<u32> = None;
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            (old, new, next) = (None, None, None);
        } else if let Some(hunk) = line.strip_prefix("@@ ") {
            next = new_start(hunk);
        } else if let Some(number) = next {
            let source = old.is_some() || new.is_some();
            match line.as_bytes().first() {
                Some(b'+') => {
                    if let Some(path) = &new {
                        found.added.entry(path.clone()).or_default().push(number);
                    }
                    next = number.checked_add(1);
                }
                Some(b'-') if source => found.removed = found.removed.saturating_add(1),
                Some(b'-' | b'\\') => {}
                Some(_) | None => next = number.checked_add(1),
            }
        } else if let Some(path) = line.strip_prefix("--- ") {
            old = source_path(path, "a/");
        } else if let Some(path) = line.strip_prefix("+++ ") {
            new = source_path(path, "b/");
        }
    }
    found
}

/// The path of a `---` or `+++` header line when it names a source file.
fn source_path(path: &str, prefix: &str) -> Option<PathBuf> {
    path.strip_prefix(prefix)
        .map(PathBuf::from)
        .filter(|path| is_source(path))
}

/// The first new line of a hunk header such as `-3,2 +3,4 @@ fn x()`.
fn new_start(hunk: &str) -> Option<u32> {
    let range = hunk
        .split_whitespace()
        .find_map(|part| part.strip_prefix('+'))?;
    range.split(',').next()?.parse().ok()
}

/// True for a `.rs` file under a `src` folder.
fn is_source(path: &Path) -> bool {
    path.extension().is_some_and(|extension| extension == "rs")
        && path
            .components()
            .any(|part| part == Component::Normal("src".as_ref()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::exit::ExitCode;
    use crate::fixture::Fixture;
    use crate::parsers::sample::{context, cut, output};

    const CLEAN: &str = include_str!("../../tests/data/parsers/diff-coverage-clean.json");
    const CLEAN_LIB: &str = include_str!("../../tests/data/parsers/diff-coverage-clean-lib.rs.txt");
    const FAILING: &str = include_str!("../../tests/data/parsers/diff-coverage-failing.json");
    const FAILING_LIB: &str =
        include_str!("../../tests/data/parsers/diff-coverage-failing-lib.rs.txt");
    const COMPILE: &[u8] =
        include_bytes!("../../tests/data/parsers/diff-coverage-compile-error.txt");
    const NO_TOOLS_TEXT: &[u8] =
        include_bytes!("../../tests/data/parsers/diff-coverage-no-llvm-tools.txt");

    /// A checkout whose merge base holds an empty `src/lib.rs` and whose working tree holds
    /// `lib`, so every line of `lib` is added. Returns the fixture and the merge-base SHA.
    fn checkout(name: &str, lib: &str) -> (Fixture, String) {
        let fixture = Fixture::new(name);
        fixture.write("src/lib.rs", "");
        fixture.git_init();
        let base = fixture.commit("base");
        fixture.write("src/lib.rs", lib);
        (fixture, base)
    }

    /// The recorded export with the recording folder replaced by the fixture root.
    fn export(sample: &str, fixture: &Fixture) -> Vec<u8> {
        sample
            .replace("/work/fixture", &fixture.root().display().to_string())
            .into_bytes()
    }

    /// The `value` of the summary finding, the one with no path.
    fn summary(output: &CheckOutput) -> String {
        let found = output.findings.iter().find(|found| found.path.is_none());
        found
            .and_then(|found| found.value.clone())
            .unwrap_or_default()
    }

    fn parsed(
        fixture: &Fixture,
        base: &str,
        status: i32,
        stdout: &[u8],
        stderr: &[u8],
    ) -> CheckOutput {
        let with_base = ParseContext {
            spec: &crate::config::gates::ParseSpec::NONE,
            merge_base: Some(base),
            ..context(fixture.root())
        };
        parse(&output(status, stdout, stderr), &with_base).unwrap()
    }

    #[test]
    fn diff_coverage_clean_sample_passes() {
        let (fixture, base) = checkout("parsers-diff-coverage-clean", CLEAN_LIB);
        let parsed = parsed(&fixture, &base, 0, &export(CLEAN, &fixture), b"");
        assert_eq!(parsed.examined, 29);
        assert_eq!(parsed.findings.len(), 1, "{:?}", parsed.findings);
        assert_eq!(
            summary(&parsed),
            "15 covered of 15 executable changed lines; 14 unmapped"
        );
    }

    #[test]
    fn diff_coverage_failing_sample_has_findings() {
        let (fixture, base) = checkout("parsers-diff-coverage-failing", FAILING_LIB);
        let parsed = parsed(&fixture, &base, 0, &export(FAILING, &fixture), b"");
        assert_eq!(parsed.examined, 33);
        let lines: Vec<Option<u32>> = parsed.findings.iter().map(|found| found.line).collect();
        assert_eq!(lines, [Some(11), Some(16), Some(17), Some(18), None]);
        assert_eq!(
            summary(&parsed),
            "13 covered of 17 executable changed lines; 16 unmapped"
        );
        let finding = &parsed.findings[0];
        assert_eq!(finding.qm, "QM-52");
        assert_eq!(finding.path.as_deref(), Some(Path::new("src/lib.rs")));
        assert_eq!(finding.fix, "add a test that runs the changed line");
    }

    #[test]
    fn diff_coverage_empty_output_is_unknown() {
        let (fixture, base) = checkout("parsers-diff-coverage-empty", CLEAN_LIB);
        let parsed = parsed(&fixture, &base, 0, b"", b"");
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
        // With no merge base there is no change set, so nothing is examined either.
        let no_base = parse(
            &output(0, &export(CLEAN, &fixture), b""),
            &context(fixture.root()),
        )
        .unwrap();
        assert_eq!(no_base.examined, 0);
    }

    #[test]
    fn diff_coverage_malformed_output_is_unknown() {
        let (fixture, base) = checkout("parsers-diff-coverage-malformed", CLEAN_LIB);
        let parsed = parsed(&fixture, &base, 0, &cut(&export(CLEAN, &fixture)), b"");
        assert_eq!(parsed.examined, 0);
        assert_eq!(parsed.findings, []);
    }

    #[test]
    fn diff_coverage_nonzero_exit_without_findings_fails() {
        let (fixture, base) = checkout("parsers-diff-coverage-nonzero", CLEAN_LIB);
        let parsed = parsed(&fixture, &base, 1, b"", COMPILE);
        assert_eq!(parsed.findings.len(), 1);
        assert_eq!(
            parsed.findings[0].message,
            "error[E0425]: cannot find value `missing` in this scope"
        );
    }

    #[test]
    fn diff_coverage_missing_llvm_tools_is_environment() {
        let fixture = Fixture::new("parsers-diff-coverage-no-tools");
        let error = parse(&output(1, b"", NO_TOOLS_TEXT), &context(fixture.root())).unwrap_err();
        assert_eq!(error.exit_code(), ExitCode::Environment);
        let HarnessError::Environment { install, .. } = error else {
            panic!("not an environment error");
        };
        assert_eq!(
            install,
            "rustup component add llvm-tools-preview --toolchain 1.100.0-aarch64-apple-darwin"
        );
    }

    #[test]
    fn diff_coverage_removed_lines_count_as_examined() {
        // A change that only removes lines has no added line, yet it still examined some.
        let fixture = Fixture::new("parsers-diff-coverage-removed");
        fixture.write("src/lib.rs", CLEAN_LIB);
        fixture.git_init();
        let base = fixture.commit("base");
        fixture.write(
            "src/lib.rs",
            &CLEAN_LIB.replace("/// Adds two numbers.\n", ""),
        );
        let parsed = parsed(&fixture, &base, 0, &export(CLEAN, &fixture), b"");
        assert_eq!(parsed.examined, 1);
        assert_eq!(parsed.findings.len(), 1, "{:?}", parsed.findings);
        assert_eq!(
            summary(&parsed),
            "0 covered of 0 executable changed lines; 0 unmapped"
        );
    }

    #[test]
    fn diff_coverage_file_missing_from_export_is_a_finding() {
        let (fixture, base) = checkout("parsers-diff-coverage-missing", CLEAN_LIB);
        fixture.write("src/other.rs", "");
        fixture.git(&["add", "src/other.rs"]);
        fixture.write("src/other.rs", "pub fn other() {}\n");
        let parsed = parsed(&fixture, &base, 0, &export(CLEAN, &fixture), b"");
        let missing: Vec<&Finding> = parsed
            .findings
            .iter()
            .filter(|found| found.path.as_deref() == Some(Path::new("src/other.rs")))
            .collect();
        assert_eq!(missing.len(), 1, "{:?}", parsed.findings);
        assert_eq!(
            missing[0].message,
            "no coverage data: the export holds no entry for this changed file"
        );
        assert_eq!(
            missing[0].fix,
            "add a test that builds and runs the file's crate"
        );
        assert_eq!(missing[0].line, Some(1));
        assert!(
            summary(&parsed).ends_with("; 15 unmapped"),
            "{}",
            summary(&parsed)
        );
    }

    #[test]
    fn changed_lines_reads_hunks() {
        let diff = "diff --git a/src/a.rs b/src/a.rs\nindex 1..2 100644\n--- a/src/a.rs\n\
                    +++ b/src/a.rs\n@@ -1,3 +1,4 @@\n keep\n-gone\n+new one\n+new two\n keep\n\
                    @@ -10 +11,0 @@\n-gone\ndiff --git a/README.md b/README.md\n--- a/README.md\n\
                    +++ b/README.md\n@@ -1 +1 @@\n-old\n+new\n";
        let changes = changed_lines(diff);
        assert_eq!(changes.added.len(), 1);
        assert_eq!(changes.added.get(Path::new("src/a.rs")), Some(&vec![2, 3]));
        assert_eq!(changes.removed, 2);
    }
}
