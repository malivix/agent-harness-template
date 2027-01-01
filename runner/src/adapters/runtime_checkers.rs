//! Read ordinary test events from a trusted report step.
mod monitor;
mod orders;
mod steps;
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
        "schedules-explored" => orders::read(&text, item, tree),
        "event-loop-slow-steps" => steps::read(&text, item, tree),
        "runtime-monitor" => monitor::read(&text, item, tree, bases),
        _ => Err(Reason::UnknownForm),
    }
}
