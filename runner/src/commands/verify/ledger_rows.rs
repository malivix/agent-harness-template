//! Writes the ledger records of one gate run (design D-7 item 1).
//!
//! - one `verify` record per `FAIL` or `UNKNOWN` row, classed by rule ([`classify`]), with the
//!   QM IDs of its step record;
//! - one `verify` record of class `flaky` per clean pass after failure on the same clean commit;
//! - one `run` record with step outcomes. A report, finding or missing result cannot
//!   establish a clean pass.
//!
//! A ledger fault is ignored: the ledger never changes the run's outcome (report-first).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::Path;
use std::time::{Duration, Instant};

use super::{Options, RecordPaths, RunInput};
use crate::config::gates::Action;
use crate::exit::HarnessError;
use crate::git;
use crate::ledger::classify::{RowFacts, classify};
use crate::ledger::{self, Class, Entry};
use crate::record::{StepRecord, StepState};
use crate::verify::crates::CARGO_FAILED;
use crate::verify::plan::Tier;
use crate::verify::render::{Row, RowKind};

/// The facts of the run the records share.
#[derive(Debug)]
pub(super) struct RunFacts<'a> {
    /// The checkout and its gate records.
    pub paths: &'a RecordPaths<'a>,
    /// The tier name.
    pub tier: &'a str,
    /// The original plan, main checkout and process environment.
    pub run: &'a RunInput<'a>,
    /// The clock, in Unix seconds.
    pub now: u64,
    /// The time of the whole tier, or `None` for a run of only some steps.
    pub wall: Option<Duration>,
    /// A single monotonic start for all lock waits in this report.
    pub started: Instant,
    /// The commit when the tree is clean.
    pub head: Option<String>,
}

/// Writes the records of the rows of a gate run in `tier` at the real clock.
pub(super) fn record_run(
    paths: &RecordPaths<'_>,
    options: &Options,
    run: &RunInput<'_>,
    rows: &[Row],
    status: Option<git::Started>,
) {
    let facts = RunFacts {
        paths,
        head: clean_head(status),
        tier: options.tier.name(),
        run,
        now: crate::clock::now(),
        wall: (!options.partial()).then(|| run.started.elapsed()),
        started: Instant::now(),
    };
    record(&facts, rows, ledger::append_from);
}

/// Writes one record for a run that stopped on `error` before its rows: `config-error` for a
/// config fault, `tool-missing` for a missing tool or setting. A usage error writes nothing.
pub(super) fn record_error(
    root: &Path,
    main: Option<&Path>,
    tier: Tier,
    error: &HarnessError,
    vars: &[(OsString, OsString)],
) {
    if crate::verify::cancellation::is_cancelled() {
        return;
    }
    let class = match error {
        HarnessError::Config { .. } => Class::ConfigError,
        HarnessError::Environment { .. } => Class::ToolMissing,
        HarnessError::Usage(_) | HarnessError::PendingCopy(_) => return,
    };
    let mut entry = Entry::new("verify", tier.name(), class, crate::clock::now());
    let (ledger_root, repo) = ledger::location_for(root, main);
    entry.repo = repo;
    entry.session = ledger::session_of(vars);
    let text = error.to_string();
    let end = text
        .find(CARGO_FAILED)
        .map_or(text.len(), |at| at + CARGO_FAILED.len());
    entry.summary = text[..end].split_whitespace().collect::<Vec<_>>().join(" ");
    // The ledger is a report: a write fault never changes the run.
    let _ignored = ledger::append(&ledger_root, &entry).is_ok();
}

/// Writes the records of `rows`, ignoring any fault.
pub(super) fn record(
    facts: &RunFacts<'_>,
    rows: &[Row],
    mut append: impl FnMut(&Path, &Entry, Instant) -> Result<(), HarnessError>,
) {
    let (ledger_root, repo) = ledger::location_for(facts.paths.root, Some(facts.run.tools_root));
    let session = ledger::session_of(facts.run.parent_env);
    let head = facts.head.clone();
    let mut earlier = BTreeMap::new();
    if head.is_some() {
        let candidates: BTreeSet<_> = rows
            .iter()
            .filter(|row| row.kind == RowKind::Pass)
            .map(|row| row.id.as_str())
            .collect();
        if !candidates.is_empty() {
            ledger::visit_kind(&ledger_root, "verify", |_, entry| {
                if entry.repo == repo && candidates.contains(entry.check.as_str()) {
                    earlier.insert(entry.check.clone(), entry);
                }
            });
        }
    }
    let stamp = |mut entry: Entry| {
        entry.repo.clone_from(&repo);
        entry.session.clone_from(&session);
        entry.head.clone_from(&head);
        entry
    };
    let mut steps = Vec::new();
    for row in rows {
        let end = match row.kind {
            RowKind::Pass => pass_outcome(&facts.paths.gate, &row.id),
            RowKind::Fail => "fail",
            RowKind::Unknown => "unknown",
            RowKind::Report => "report",
            RowKind::Missing => {
                let mut entry = Entry::new("verify", &row.id, Class::ToolMissing, facts.now);
                entry.summary = row.lines.first().cloned().unwrap_or_default();
                let _ignored = append(&ledger_root, &stamp(entry), facts.started).is_ok();
                continue;
            }
            RowKind::Skip | RowKind::Defer | RowKind::GateDiff => continue,
        };
        steps.push((row.id.clone(), end.to_owned()));
        let entry = if row.kind.fails() {
            Some(failure(facts, row))
        } else if end == "clean" {
            flaky(earlier.get(&row.id), head.as_deref(), row, facts.now)
        } else {
            None
        };
        if let Some(entry) = entry {
            // The ledger is a report: a write fault never changes the run.
            let _ignored = append(&ledger_root, &stamp(entry), facts.started).is_ok();
        }
    }
    let mut run = Entry::new("run", facts.tier, Class::Run, facts.now);
    run.steps = steps;
    run.wall_ms = facts
        .wall
        .and_then(|wall| u64::try_from(wall.as_millis()).ok());
    run.summary = format!("{} step outcomes", run.steps.len());
    let _ignored = append(&ledger_root, &stamp(run), facts.started).is_ok();
}

/// A successful gate can still report findings. Only a matching result with
/// examined inputs and no findings establishes a clean execution.
fn pass_outcome(folder: &Path, step: &str) -> &'static str {
    let Some(record) = read_record(folder, step) else {
        return "unverified";
    };
    if record.step != step || record.state != StepState::Ok || record.examined == 0 {
        "unverified"
    } else if record.findings.is_empty() {
        "clean"
    } else {
        "findings"
    }
}

/// Asks what [`clean_head`] answers. `None` in a run over the index and without Git.
pub(super) fn start_status(root: &Path, options: &Options) -> Option<git::Started> {
    let is_asked = !options.staged && root.join(".git").exists();
    is_asked.then(|| git::start_status(root).ok()).flatten()
}

/// The `HEAD` commit when the tree is clean, else `None`: only a clean commit tells a flaky step
/// from a fixed one.
fn clean_head(status: Option<git::Started>) -> Option<String> {
    let (head, clean) = git::head_and_clean_of(status?).ok()?;
    head.filter(|_| clean)
}

/// The record of a failing or unknown row.
fn failure(facts: &RunFacts<'_>, row: &Row) -> Entry {
    let step = facts
        .run
        .planned
        .iter()
        .find(|planned| planned.step.id == row.id)
        .map(|planned| &planned.step);
    let parser = step.map_or("", |step| match &step.action {
        Action::Check(_) => "check",
        Action::Program { .. } => step.parse.parser_of(&step.id),
    });
    let summary = row.lines.first().map_or("", String::as_str);
    let class = classify(&RowFacts {
        step: &row.id,
        parser,
        unknown: row.kind == RowKind::Unknown,
        summary,
    });
    let mut entry = Entry::new("verify", &row.id, class, facts.now);
    let record = read_record(&facts.paths.gate, &row.id);
    let mut rules: BTreeSet<String> = record
        .iter()
        .flat_map(|record| record.findings.iter().map(|finding| finding.qm.clone()))
        .collect();
    if rules.is_empty()
        && let Some(measure) = step.and_then(|step| step.parse.measure.clone())
    {
        rules.insert(measure);
    }
    entry.rules = rules.into_iter().collect();
    entry.measured = record.iter().any(|record| {
        record
            .findings
            .iter()
            .any(|finding| finding.value.is_some() && finding.limit.is_some())
    });
    // The first line of a check's row only counts its findings. The next one that is no note is
    // the first.
    let mut causes = row.lines.iter().skip(1);
    let first = causes
        .find(|line| !line.starts_with("note: "))
        .filter(|_| summary.ends_with(" failing findings"));
    first
        .map_or(summary, String::as_str)
        .clone_into(&mut entry.summary);
    entry
}

/// A `flaky` record when the step's last record failed on the same clean commit.
fn flaky(earlier: Option<&Entry>, head: Option<&str>, row: &Row, now: u64) -> Option<Entry> {
    let head = head?;
    let last = earlier?;
    let failed_here = last.head.as_deref() == Some(head) && last.class != Class::Flaky;
    failed_here.then(|| {
        let mut entry = Entry::new("verify", &row.id, Class::Flaky, now);
        entry.rules.clone_from(&last.rules);
        entry.summary = format!(
            "failed ({}) then passed on the same commit",
            last.class.name()
        );
        entry
    })
}

/// The step record of `step` this run wrote, if it reads.
fn read_record(folder: &Path, step: &str) -> Option<StepRecord> {
    let path = folder.join(format!("{step}.json"));
    let text = std::fs::read_to_string(path).ok()?;
    StepRecord::from_json(&text).ok()
}
