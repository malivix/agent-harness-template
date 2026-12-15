//! Compact diagnostics for the scheduled QM-82 step. The raw streams stay in the run folder.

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
}

impl<'a> Report<'a> {
    pub(super) fn new(head: &'a logs::MeasuredHead) -> Self {
        Self {
            head,
            line: UNAVAILABLE.to_owned(),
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
            && let Some(line) = locations(root, self.head, &run.output.stdout, deadline)
        {
            self.line = line;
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
// Limit the additional JSON parse. The original log is independent of this display.
const MAX_REPORT_BYTES: usize = 8 * 1024 * 1024;

fn locations(
    root: &Path,
    head: &logs::MeasuredHead,
    bytes: &[u8],
    deadline: run_step::Deadline,
) -> Option<String> {
    if !head.clean || bytes.len() > MAX_REPORT_BYTES {
        return None;
    }
    let summary = parse(bytes)?;
    let mut list = git::tree_records(root, &head.commit)?;
    let run_step::Listing::Output(tree) = run_step::list_output(&mut list, Some(deadline)).ok()?
    else {
        return None;
    };
    if tree.status != Some(0) || !tree.stdout.ends_with(&[0]) {
        return None;
    }
    let indexes = source_indexes(&tree.stdout, &summary)?;
    let line = render(&head.commit, bytes, summary, &indexes)?;
    clean_at_commit(root, &head.commit, deadline).then_some(line)
}

fn parse(bytes: &[u8]) -> Option<Summary> {
    let summary: Summary = serde_json::from_slice(bytes).ok()?;
    let count = summary.errors.checked_add(summary.timeouts)?;
    if count == 0 || count > summary.total || count > DISPLAY_BYTES / 4 {
        return None;
    }
    Some(summary)
}

/// Count every Git entry, including links. Only normal files can supply positions.
fn source_indexes<'a>(tree: &'a [u8], summary: &Summary) -> Option<BTreeMap<&'a [u8], usize>> {
    let mut indexes = BTreeMap::new();
    for (index, record) in tree.split(|byte| *byte == 0).enumerate() {
        if record.starts_with(b"100644 blob ") || record.starts_with(b"100755 blob ") {
            let path = record.splitn(2, |byte| *byte == b'\t').nth(1)?;
            if let Ok(name) = std::str::from_utf8(path)
                && (summary.error_map.contains_key(name) || summary.timeout_map.contains_key(name))
            {
                indexes.insert(path, index + 1);
            }
        }
    }
    Some(indexes)
}

fn render(
    commit: &str,
    bytes: &[u8],
    summary: Summary,
    indexes: &BTreeMap<&[u8], usize>,
) -> Option<String> {
    let mut line = format!("Link locations v1 {commit} {}", sha256::hex(bytes));
    for (kind, expected, map) in [
        ('E', summary.errors, summary.error_map),
        ('T', summary.timeouts, summary.timeout_map),
    ] {
        let count = append_positions(&mut line, kind, map, indexes)?;
        if count != expected {
            return None;
        }
    }
    Some(line)
}

fn append_positions(
    line: &mut String,
    kind: char,
    map: BTreeMap<String, Vec<Entry>>,
    indexes: &BTreeMap<&[u8], usize>,
) -> Option<usize> {
    let mut seen = 0;
    for (path, mut entries) in map {
        let index = indexes.get(path.as_bytes())?;
        if entries.is_empty() {
            return None;
        }
        seen += entries.len();
        entries.sort_unstable_by(|left, right| left.span.cmp(&right.span));
        write!(line, " {kind}{index}:").ok()?;
        for (i, entry) in entries.iter().enumerate() {
            if i > 0 {
                line.push(',');
            }
            write!(line, "{}.{}", entry.span.line, entry.span.column).ok()?;
            if line.len() > DISPLAY_BYTES {
                return None;
            }
        }
    }
    Some(seen)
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
