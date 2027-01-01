//! Read completed test database reports. The runner never opens the database.
mod constraints;
mod queries;
pub(crate) use queries::Preparation;

use super::records::{self, Layout};
use super::tool_reports::text_of;
use super::{Adapter, Evidence, EvidenceFact, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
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
        _ => Err(Reason::UnknownForm),
    }
}
