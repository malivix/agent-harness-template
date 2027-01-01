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
            records::example,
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

use records::{Report, check_bases, ordered, snapshots, validate};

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
