//! Read ordinary test events from a trusted report step.
mod monitor;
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
            |_| "run.events.json",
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
        "runtime-monitor" => monitor::read(&text, item, tree, bases),
        _ => Err(Reason::UnknownForm),
    }
}
