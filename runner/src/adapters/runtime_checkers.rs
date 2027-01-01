//! Read ordinary test events from a trusted report step.
mod counters;
mod handoffs;
mod monitor;
mod nesting;
mod orders;
mod steps;
mod waits;
use super::records::{self, Layout};
use super::tool_reports::text_of;
use super::{Adapter, Evidence, EvidenceFact, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use std::path::Path;

pub(super) const ADAPTER: Runtime = Runtime;
#[derive(Clone, Copy, Debug)]
pub(super) struct Runtime;

impl Adapter for Runtime {
    fn name(&self) -> &'static str {
        "runtime_checkers"
    }
    fn reads_reports(&self) -> bool {
        true
    }
    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        Ok(records::collect(
            request,
            Layout::Separate,
            read,
            |row| match row {
                "event-loop-slow-steps" => "run.steps.json",
                "schedules-explored" => "run.orders.json",
                "sync-pair-coverage" => "run.handoffs.json",
                "data-races" => "run.counters.json",
                "lock-order-cycles" => "run.nesting.json",
                "lock-contention" => "run.waits.json",
                _ => "run.events.json",
            },
        ))
    }
}
fn source(path: &str, name: &str, lang: &str) -> bool {
    let ext = Path::new(path).extension().and_then(|s| s.to_str());
    path.len() <= 4096
        && records::valid_target(name, path)
        && matches!(
            (lang, ext),
            ("go", Some("go"))
                | ("python", Some("py"))
                | ("rust", Some("rs"))
                | ("typescript", Some("ts" | "tsx"))
        )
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
        "sync-pair-coverage" => handoffs::read(&text, item, tree),
        "data-races" => counters::read(&text, item, tree, bases),
        "lock-order-cycles" => nesting::read(&text, item, tree, bases),
        "lock-contention" => waits::read(&text, item, tree, bases),
        "schedules-explored" => orders::read(&text, item, tree),
        "event-loop-slow-steps" => steps::read(&text, item, tree),
        "runtime-monitor" => monitor::read(&text, item, tree, bases),
        _ => Err(Reason::UnknownForm),
    }
}

fn counts<const N: usize>(
    row: &str,
    item: &str,
    (path, line): (&str, u32),
    name: &str,
    readings: [(&str, f64); N],
) -> Vec<EvidenceFact> {
    readings
        .into_iter()
        .map(|(unit, value)| EvidenceFact {
            row: row.into(),
            item: item.into(),
            path: Some(path.into()),
            line: Some(line),
            name: Some(name.into()),
            value,
            base: None,
            unit: Some(unit.into()),
            tries: None,
            text: None,
        })
        .collect()
}

fn comparison<'a, T>(bases: &'a [String], runs: &'a [T]) -> Result<(&'a str, &'a T), Reason> {
    match (bases, runs) {
        ([base], [run]) => Ok((base, run)),
        _ => Err(Reason::NoBaseReport),
    }
}

fn occurrence(
    (row, detail): (&str, &str),
    item: &str,
    (path, line): (&str, u32),
    name: String,
    before: f64,
) -> EvidenceFact {
    EvidenceFact {
        row: row.into(),
        item: item.into(),
        path: Some(path.into()),
        line: Some(line),
        name: Some(name),
        value: 1.0,
        base: Some(before),
        unit: None,
        tries: None,
        text: Some(detail.into()),
    }
}
