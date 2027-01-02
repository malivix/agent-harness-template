//! Writes the ledger records of one gate run (design D-7 item 1).
//!
//! - one `verify` record per `FAIL` or `UNKNOWN` row, classed by rule ([`classify`]), with the
//!   QM IDs of its step record;
//! - one `verify` record of class `flaky` per clean pass after failure on the same clean commit;
//! - one `run` record with step outcomes and times, and with the files that it checked. A report,
//!   finding or missing result cannot establish a clean pass;
//! - one `value` record per scheduled run, with the measures that are compared with their past.
//!
//! A ledger fault is ignored: the ledger never changes the run's outcome (report-first).

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

use super::{Options, RecordPaths, RunInput};
use crate::checks::ReadingCell;
use crate::config::gates::Action;
use crate::exit::HarnessError;
use crate::git;
use crate::ledger::classify::{RowFacts, classify};
use crate::ledger::{self, Class, Entry};
use crate::measures::{Catalog, LimitKind};
use crate::record::{StepRecord, StepState};
use crate::verify::crates::CARGO_FAILED;
use crate::verify::plan::{PlannedStep, Tier, Verdict};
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
    /// The Git tree of the files when none changed during the run.
    pub tree: Option<String>,
}

/// The cell for what the checks of a run read. It also asks Git, beside the run, which files these
/// are.
pub(super) fn cell(
    root: &Path,
    (options, planned): (&Options, &[PlannedStep]),
    (run_dir, changed): (&Path, &[PathBuf]),
) -> ReadingCell {
    let adapters = super::asking::adapters(planned);
    // Asking for measures directly includes the extra rows. Keep the actual
    // step plan, ledger tier and other checks of this local run unchanged.
    let extra = !options.ci
        && options.selection == super::Selection::Tier
        && options.names_steps()
        && (options.filter.iter().any(|id| id == super::one::MEASURES)
            || adapters
                .iter()
                .any(|name| matches!(name.as_str(), "builds" | "named_tests")));
    let report_tier = if extra { Tier::Scheduled } else { options.tier };
    let cell = ReadingCell::of_run(root, adapters).for_report(report_tier, run_dir);
    let cell =
        if options.tier == Tier::Scheduled && options.passes == super::Passes::Reuse && !options.ci
        {
            cell.with_store()
        } else {
            cell
        };
    if options.staged || options.partial() || !root.join(".git").exists() {
        return cell;
    }
    cell.with_tree(git::FilesTree::start(root, run_dir.join("tree"), changed))
}

/// Writes the records of the rows of a gate run in `tier` at the real clock.
pub(super) fn record_run(
    paths: &RecordPaths<'_>,
    options: &Options,
    run: &RunInput<'_>,
    rows: &[Row],
    status: Option<git::Started>,
) {
    let tree = run.context.reading.and_then(ReadingCell::tree);
    let (head, tree) = match (status, tree) {
        (Some(status), Some(tree)) => tree.at_end(status),
        (status, _) => (clean_head(status), None),
    };
    let facts = RunFacts {
        paths,
        head,
        tree,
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
    let mut tests = Vec::new();
    let mut run = Entry::new("run", facts.tier, Class::Run, facts.now);
    for row in rows {
        let end = match row.kind {
            RowKind::Pass => pass_outcome(&facts.paths.gate, &row.id),
            RowKind::Fail => "fail",
            RowKind::Unknown => "unknown",
            RowKind::Report => "report",
            RowKind::Missing => {
                steps.push((row.id.clone(), "unknown".to_owned()));
                let mut entry = Entry::new("verify", &row.id, Class::ToolMissing, facts.now);
                entry.summary = row.lines.first().cloned().unwrap_or_default();
                let _ignored = append(&ledger_root, &stamp(entry), facts.started).is_ok();
                continue;
            }
            RowKind::Skip | RowKind::Defer | RowKind::GateDiff => continue,
        };
        steps.push((row.id.clone(), end.to_owned()));
        let entry = if row.kind.fails() {
            Some(failure(facts, row, &mut tests, &mut run.completed_stops))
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
    run.steps = steps;
    run.wall_ms = facts
        .wall
        .and_then(|wall| u64::try_from(wall.as_millis()).ok());
    run.summary = format!("{} step outcomes", run.steps.len());
    run.tree.clone_from(&facts.tree);
    run.step_ms = step_times(facts.run.run_dir);
    if !tests.is_empty() {
        run.failures = completed_failures(facts.run.run_dir, &run, tests);
    }
    if !run.step_ms.is_empty() {
        (run.cold, run.tool) = build_folders(facts.run);
    }
    let _ignored = append(&ledger_root, &stamp(run), facts.started).is_ok();
    if facts.tier != Tier::Scheduled.name() || facts.wall.is_none() {
        return;
    }
    let mut past = Entry::new("value", facts.tier, Class::Run, facts.now);
    past.values = values(facts.run.run_dir);
    if !past.values.is_empty() {
        past.summary = format!("{} values", past.values.len());
        drop(append(&ledger_root, &stamp(past), facts.started));
    }
}

/// The file `name` of a run folder.
fn json_of(run_dir: &Path, name: &str) -> serde_json::Value {
    let text = std::fs::read(run_dir.join(name)).unwrap_or_default();
    serde_json::from_slice(&text).unwrap_or_default()
}

/// The time of each step that ran to its end, from `timing.json`.
fn step_times(run_dir: &Path) -> Vec<(String, u64)> {
    let timing = json_of(run_dir, "timing.json");
    let steps = timing["steps"].as_array().into_iter().flatten();
    let steps = steps.filter(|step| step["reused"] != true && step["cut"].is_null());
    let time = |step: &serde_json::Value| {
        Some((step["step"].as_str()?.to_owned(), step["wall_ms"].as_u64()?))
    };
    steps.filter_map(time).collect()
}

/// Whether Cargo made a build folder during the run, and the compiler that it names. Other
/// languages leave no such mark, so for them nobody knows.
fn build_folders(run: &RunInput<'_>) -> (Option<bool>, Option<String>) {
    let start = SystemTime::now().checked_sub(run.started.elapsed());
    let steps = run.planned.iter().filter(|own| own.verdict == Verdict::Run);
    let folders: BTreeSet<&Path> = steps
        .filter(|own| matches!(own.step.action, Action::Program { .. }))
        .map(|own| own.step.dir.as_deref().map_or(Path::new(""), Path::new))
        .collect();
    let (mut cold, mut tool) = (None, None);
    for folder in folders {
        let target = run.root.join(folder).join("target");
        // Cargo writes it once, when it makes the folder.
        let made = target.join("CACHEDIR.TAG").metadata();
        let Some(made) = made.and_then(|meta| meta.modified()).ok() else {
            continue;
        };
        let is_new = start.is_some_and(|start| made >= start);
        cold = Some(cold.unwrap_or(false) || is_new);
        let info = json_of(&target, ".rustc_info.json");
        let outputs = info["outputs"].as_object().into_iter().flatten();
        let mut lines = outputs.filter_map(|(_, own)| own["stdout"].as_str());
        let version = lines.find_map(|text| text.strip_prefix("rustc ")?.split_whitespace().next());
        tool = tool.or_else(|| version.map(|version| format!("rustc {version}")));
    }
    (cold, tool)
}

/// More values than this are a list of files, and no past is kept for them.
const VALUES: usize = 20;

#[cfg(test)]
mod tests;

// Six readings share the same page, browser, viewport and version. Keep one
// key per state so twenty complete runs fit the bounded history reader.
fn page_values(found: &[serde_json::Value]) -> Vec<(String, String, serde_json::Value)> {
    if found.len() > 6 * 128 {
        return Vec::new();
    }
    let mut groups = BTreeMap::<&str, serde_json::Map<String, serde_json::Value>>::new();
    for one in found {
        let Some((state, metric)) = one["item"].as_str().and_then(|s| s.rsplit_once(" / ")) else {
            continue;
        };
        let value = &one["value"];
        let number = if value["bound"] == "exact" {
            value["number"].clone()
        } else {
            serde_json::Value::Null
        };
        groups
            .entry(state)
            .or_default()
            .entry(metric)
            .and_modify(|v| *v = serde_json::Value::Null)
            .or_insert(number);
    }
    groups
        .into_iter()
        .map(|(name, data)| {
            (
                "lighthouse-score".to_owned(),
                crate::sha256::hex(name.as_bytes()),
                serde_json::Value::Object(data),
            )
        })
        .collect()
}

/// The values of the rows that are compared with their own past, from `profile.json`.
fn values(run_dir: &Path) -> Vec<(String, String, serde_json::Value)> {
    let profile = json_of(run_dir, "profile.json");
    let Ok(catalog) = Catalog::load() else {
        return Vec::new();
    };
    let mut all = Vec::new();
    for row in profile["rows"].as_array().into_iter().flatten() {
        let own = row["row"].as_str().and_then(|name| catalog.find(name));
        let found = row["found"].as_array();
        let (Some(own), Some(found)) = (own, found) else {
            continue;
        };
        if own.id.0 == "lighthouse-score" && own.text.limit.kind == LimitKind::Trend {
            all.extend(page_values(found));
            continue;
        }
        // A bounded set of numeric columns has two readings per feature, even
        // when there are no files in the result. Keep both series together.
        let distances = own.id.0 == "distribution-distance";
        let capacity = if distances { 2 * 128 } else { VALUES };
        if own.text.limit.kind != LimitKind::Trend || found.len() > capacity {
            continue;
        }
        all.extend(found.iter().map(|one| {
            let item = [&one["path"], &one["item"]].map(|part| part.as_str().unwrap_or_default());
            let mut value = one["value"].clone();
            if distances && let Some(data) = value.as_object_mut() {
                data.remove("text");
            }
            (
                own.id.0.to_owned(),
                crate::measures::history_item(own.id, item.join(" ").trim()).into_owned(),
                value,
            )
        }));
    }
    all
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

/// A timing record rules out reused results and steps cut short.
fn completed_failures(
    folder: &Path,
    run: &Entry,
    tests: Vec<(String, String)>,
) -> Option<ledger::TestFailures> {
    let finished: BTreeSet<_> = run.step_ms.iter().map(|(id, _)| id).collect();
    if !tests.iter().all(|(id, _)| finished.contains(id)) {
        return None;
    }
    let attempt = folder.file_name()?.to_str()?.to_owned();
    Some(ledger::TestFailures { attempt, tests })
}

/// Keep one digest per test, without copying arguments or diagnostic text.
fn named_tests(record: &StepRecord, tests: &mut Vec<(String, String)>) {
    let names = record.findings.iter().map(|one| one.test_id.as_ref());
    let Some(names) = names.collect::<Option<BTreeSet<_>>>() else {
        return;
    };
    tests.extend(
        names
            .into_iter()
            .map(|name| (record.step.clone(), name.clone())),
    );
}

/// The record of a failing or unknown row.
fn failure(
    facts: &RunFacts<'_>,
    row: &Row,
    tests: &mut Vec<(String, String)>,
    completed: &mut Vec<String>,
) -> Entry {
    let step = facts
        .run
        .planned
        .iter()
        .find(|planned| planned.step.id == super::per_unit::base(&row.id))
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
    if facts.wall.is_some()
        && row.kind == RowKind::Fail
        && !row.did_not_finish
        && let Some(result) = &record
        && result.step == row.id
        && result.state == StepState::Fail
        && result.examined > 0
        && result.expected.is_none_or(|n| result.examined >= n)
        && result.unread.is_empty()
    {
        completed.push(row.id.clone());
        if facts.tier == Tier::Full.name() && step.is_some_and(super::lost_tests::runs_tests) {
            named_tests(result, tests);
        }
    }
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
