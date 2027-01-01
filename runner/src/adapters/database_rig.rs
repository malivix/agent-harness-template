//! Read completed test database reports. The runner never opens the database.
mod calls;
pub(crate) use calls::DriverCounts;
mod compatibility;
mod constraints;
mod edits;
mod isolation;
mod locks;
pub(crate) use locks::LockCounts;
mod parallel;
pub(crate) use parallel::ConcurrentRuns;
mod plans;
pub(crate) use plans::PageGrowth;
mod queries;
mod recovery;
pub(crate) use queries::Preparation;

use super::records::{self, Layout};
use super::tool_reports::text_of;
use super::{Adapter, Evidence, EvidenceFact, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

pub(super) const ADAPTER: Database = Database;

#[derive(Clone, Copy, Debug)]
pub(super) struct Database;

impl Adapter for Database {
    fn name(&self) -> &'static str {
        "database_rig"
    }

    fn reads_reports(&self) -> bool {
        true
    }

    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        Ok(records::collect(
            request,
            Layout::Inventory,
            read,
            |row| match row {
                "queries-off-schema" => "run.prepared.json",
                "old-release-new-schema" => "run.compatibility.json",
                "calls-per-item" => "run.item-calls.json",
                "query-config-mutants" => "run.query-edits.json",
                "business-rule-under-parallel" => "run.parallel.json",
                "db-lock-order-cycles" => "run.lock-order.json",
                "isolation-anomalies" => "run.isolation.json",
                "replication-lag" => "run.replicas.json",
                "restore-drill" => "run.restore.json",
                "planner-q-error" | "pages-per-row" | "query-time" => "run.pg-plans.json",
                _ => "run.constraints.json",
            },
        ))
    }
}

fn read(
    row: &str,
    path: &Path,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let text = text_of(path)?;
    if text.len() > 8 << 20 {
        return Err(Reason::TooLarge);
    }
    match row {
        "constraint-coverage" => constraints::read(&text, item, tree, bases),
        "queries-off-schema" => queries::read(&text, item, tree, bases),
        "old-release-new-schema" => compatibility::read(&text, item, tree, bases),
        "calls-per-item" => calls::read(&text, item, tree, bases),
        "query-config-mutants" => edits::read(&text, item, tree, bases),
        "business-rule-under-parallel" => parallel::read(&text, item, tree, bases),
        "db-lock-order-cycles" => locks::read(&text, item, tree),
        "isolation-anomalies" => isolation::read(&text, item, tree, bases),
        "replication-lag" | "restore-drill" => recovery::read(row, &text, item, tree),
        "planner-q-error" | "pages-per-row" | "query-time" => {
            plans::read(row, &text, item, tree, bases)
        }
        _ => Err(Reason::UnknownForm),
    }
}

fn validate(
    format: u32,
    producer: &str,
    version: &str,
    head: &str,
    tree: &str,
) -> Result<(), Reason> {
    if format != 1
        || !records::label(producer)
        || version.trim().is_empty()
        || version.len() > 128
        || version.chars().any(char::is_control)
    {
        return Err(Reason::UnknownForm);
    }
    if tree.is_empty() || head != tree {
        return Err(Reason::OtherTree);
    }
    Ok(())
}

fn index_entry<'a, T>(
    entries: &mut BTreeMap<&'a str, &'a T>,
    entry: &'a T,
    name: &'a str,
    path: &str,
    line: u32,
) -> Result<(), Reason> {
    if line == 0
        || path.len() > 4096
        || !records::valid_target(name, path)
        || entries.insert(name, entry).is_some()
    {
        return Err(Reason::UnclearLink);
    }
    Ok(())
}

fn check_bases(count: usize, bases: &[String]) -> Result<(), Reason> {
    if bases.is_empty() || bases.len() != count {
        return Err(Reason::NoBaseReport);
    }
    if bases.len() > 4 {
        return Err(Reason::TooManyBases);
    }
    Ok(())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report<T> {
    format: u32,
    producer: String,
    version: String,
    complete: bool,
    head: T,
    bases: Vec<T>,
}

/// Return a complete comparison in Git's order, independent of serialization order.
fn snapshots<T: serde::de::DeserializeOwned>(
    text: &str,
    tree: &str,
    bases: &[String],
    revision: fn(&T) -> &str,
) -> Result<(T, Vec<T>), Reason> {
    let report: Report<T> = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    ordered(report, tree, bases, revision)
}

fn ordered<T>(
    report: Report<T>,
    tree: &str,
    bases: &[String],
    revision: fn(&T) -> &str,
) -> Result<(T, Vec<T>), Reason> {
    if !report.complete {
        return Err(Reason::ReportCut);
    }
    validate(
        report.format,
        &report.producer,
        &report.version,
        revision(&report.head),
        tree,
    )?;
    check_bases(report.bases.len(), bases)?;
    let mut previous = BTreeMap::new();
    for snapshot in report.bases {
        let id = revision(&snapshot);
        if id.is_empty() || previous.insert(id.to_owned(), snapshot).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    let history = bases
        .iter()
        .map(|base| previous.remove(base).ok_or(Reason::OtherTree))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((report.head, history))
}
