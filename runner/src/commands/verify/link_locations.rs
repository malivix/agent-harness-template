//! Compact diagnostics for the scheduled QM-82 step. The raw streams stay in the run folder.

mod decode;
pub(in crate::commands) use decode::run;
pub use decode::{copy_link_input, read_link_report};

use super::{Action, Step, logs, run_step};
use crate::{git, sha256};
use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::Path;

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

const UNAVAILABLE: &str = "Link locations unavailable.";

/// One safe replacement for the parser's diagnostic and the console log tail.
pub(super) struct Report<'a> {
    head: &'a logs::MeasuredHead,
    pub(super) line: String,
    /// The timeout count of a proven report with no error. A timeout does not
    /// show a dead link: a server can stall the address of the worker.
    pub(super) timeouts_only: Option<usize>,
}

impl<'a> Report<'a> {
    pub(super) fn new(head: &'a logs::MeasuredHead) -> Self {
        Self {
            head,
            line: UNAVAILABLE.to_owned(),
            timeouts_only: None,
        }
    }

    pub(super) fn fix(&self) -> &'static str {
        if self.line == UNAVAILABLE {
            "fix: run cargo xtask verify scheduled --step links-online at this commit"
        } else {
            "fix: save this FAIL line and run cargo xtask link-locations < report.txt at this commit"
        }
    }

    /// The runner has already saved both streams. The exit-code parser needs
    /// only the original status and a safe message, even at the gate stage.
    pub(super) fn redact(
        &mut self,
        root: &Path,
        run: &mut run_step::ProgramRun,
        deadline: run_step::Deadline,
    ) {
        if run.output.status == Some(2)
            && !run.timed_out
            && run.fault.is_none()
            && let Some((line, timeouts_only)) =
                locations(root, self.head, &run.output.stdout, deadline)
        {
            self.line = line;
            self.timeouts_only = timeouts_only;
        }
        run.output.stdout = self.line.as_bytes().to_vec();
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
    line: std::num::NonZeroU32,
    column: std::num::NonZeroU32,
}

// One CI display line, as for step_results. Do not retain a partial list.
const DISPLAY_BYTES: usize = 4096;
// Keep the original cap even when shorter encodings would fit more positions.
const MAX_POSITIONS: usize = 1024;
// Limit the additional JSON parse. The original log is independent of this display.
const MAX_REPORT_BYTES: usize = 8 * 1024 * 1024;

fn locations(
    root: &Path,
    head: &logs::MeasuredHead,
    bytes: &[u8],
    deadline: run_step::Deadline,
) -> Option<(String, Option<usize>)> {
    if !head.clean || bytes.len() > MAX_REPORT_BYTES {
        return None;
    }
    let summary = parse(bytes)?;
    let timeouts_only = (summary.errors == 0).then_some(summary.timeouts);
    let tree = read_tree(root, &head.commit, deadline)?;
    let indexes = source_indexes(&tree, &summary);
    let line = render(&head.commit, bytes, summary, &indexes)?;
    clean_at_commit(root, &head.commit, deadline).then_some((line, timeouts_only))
}

fn read_tree(root: &Path, commit: &str, deadline: run_step::Deadline) -> Option<Vec<u8>> {
    let mut list = git::tree_records(root, commit)?;
    list.env("GIT_NO_LAZY_FETCH", "1");
    let run_step::Listing::Output(tree) = run_step::list_output(&mut list, Some(deadline)).ok()?
    else {
        return None;
    };
    (tree.status == Some(0) && tree.stdout.ends_with(&[0])).then_some(tree.stdout)
}

fn parse(bytes: &[u8]) -> Option<Summary> {
    let summary: Summary = serde_json::from_slice(bytes).ok()?;
    let count = summary.errors.checked_add(summary.timeouts)?;
    if count == 0 || count > summary.total || count > MAX_POSITIONS {
        return None;
    }
    Some(summary)
}

/// Keep the one-based Git index even across symlinks and submodules.
fn sources(tree: &[u8]) -> impl Iterator<Item = (usize, &str)> {
    tree.split(|byte| *byte == 0)
        .enumerate()
        .filter_map(|(index, record)| {
            if !record.starts_with(b"100644 blob ") && !record.starts_with(b"100755 blob ") {
                return None;
            }
            let path = record.splitn(2, |byte| *byte == b'\t').nth(1)?;
            Some((index + 1, std::str::from_utf8(path).ok()?))
        })
}

fn source_indexes<'a>(tree: &'a [u8], summary: &Summary) -> BTreeMap<&'a str, usize> {
    let mut indexes = BTreeMap::new();
    for (index, path) in sources(tree) {
        if summary.error_map.contains_key(path) || summary.timeout_map.contains_key(path) {
            indexes.insert(path, index);
        }
    }
    indexes
}

/// Build both forms in one sorted pass. Only v2 needs a trailing checksum.
fn render(
    commit: &str,
    bytes: &[u8],
    summary: Summary,
    indexes: &BTreeMap<&str, usize>,
) -> Option<String> {
    let digest = sha256::hex(bytes);
    let mut plain = format!("Link locations v1 {commit} {digest}");
    let mut compact = format!("Link locations v2 {commit} {digest}");
    for (kind, expected, map) in [
        ('E', summary.errors, summary.error_map),
        ('T', summary.timeouts, summary.timeout_map),
    ] {
        let mut seen = 0;
        for (path, mut entries) in map {
            let index = indexes.get(path.as_str())?;
            if entries.is_empty() || entries.len() > expected - seen {
                return None;
            }
            seen += entries.len();
            entries.sort_unstable_by(|left, right| left.span.cmp(&right.span));
            write!(plain, " {kind}{index}:").ok()?;
            write!(compact, " {kind}{index}:").ok()?;
            append_positions(&mut plain, &mut compact, &entries)?;
        }
        if seen != expected {
            return None;
        }
    }
    if plain.len() <= DISPLAY_BYTES {
        return Some(plain);
    }
    let checksum = sha256::hex(compact.as_bytes());
    write!(compact, " {checksum}").ok()?;
    (compact.len() <= DISPLAY_BYTES).then_some(compact)
}

/// Restart both coordinates at each source and each kind. A zero line
/// difference preserves two occurrences at the same position.
fn append_positions(plain: &mut String, compact: &mut String, entries: &[Entry]) -> Option<()> {
    let mut previous = (0, 0);
    for entry in entries {
        let line = entry.span.line.get();
        let column = entry.span.column.get();
        if previous.0 != 0 {
            plain.push(',');
            compact.push(',');
        }
        write!(plain, "{line}.{column}").ok()?;
        write!(compact, "{}", line.checked_sub(previous.0)?).ok()?;
        if column != previous.1 {
            write!(compact, ".{column}").ok()?;
        }
        previous = (line, column);
    }
    Some(())
}

/// Match the gate's clean checkout rule within the remaining step time.
fn clean_at_commit(root: &Path, commit: &str, deadline: run_step::Deadline) -> bool {
    let Ok(run_step::Listing::Output(status)) =
        run_step::list_output(&mut git::status_with_head(root), Some(deadline))
    else {
        return false;
    };
    let expected = format!("# branch.oid {commit}");
    let mut lines = status.stdout.split(|byte| *byte == 0);
    status.status == Some(0)
        && lines.next() == Some(expected.as_bytes())
        && lines.all(|line| line.is_empty() || line.starts_with(b"# "))
}
