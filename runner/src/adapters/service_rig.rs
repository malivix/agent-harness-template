//! Read local service experiments without starting the service.
use super::{Adapter, Evidence, EvidenceFact, Request, Room, records};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use std::path::Path;

mod dependencies;
mod erasure;
mod load;
mod overload;
pub(crate) use dependencies::{Attempt, Blocked, DependencyRun, DependencyTrace, Fault, Monitor};
pub(crate) use overload::Surge;
mod register;
mod replies;
pub(crate) use replies::ReplyObservation;
mod spans;
mod totals;
pub(crate) use load::Statistic;
pub(crate) use spans::TraceObservation;
pub(crate) use totals::PairedTotals;

pub(super) const ADAPTER: Service = Service;

#[derive(Clone, Copy, Debug)]
pub(super) struct Service;

impl Adapter for Service {
    fn name(&self) -> &'static str {
        "service_rig"
    }

    fn reads_reports(&self) -> bool {
        true
    }

    fn run(&self, request: &Request, _room: &Room) -> Result<Evidence, HarnessError> {
        Ok(records::collect(
            request,
            records::Layout::Inventory,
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
    let text = records::experiment_text(path)?;
    match row {
        "dependency-fault-coverage" | "optional-became-critical" | "fault-visibility" => {
            dependencies::read(row, &text, item, tree, bases)
        }
        "goodput-under-overload" | "resource-saturation" => {
            overload::read(row, &text, item, tree, bases)
        }
        "cross-service-rule" => totals::read(&text, item, tree, bases),
        "erasure-completeness" => erasure::read(&text, item, tree),
        "linearizability" => register::read(&text, item, tree),
        "answers-off-contract" | "wrong-success-answers" | "operation-coverage" => {
            replies::read(row, &text, item, tree, bases)
        }
        "broken-traces" | "fan-out-tail" | "undeclared-service-links" => {
            spans::read(row, &text, item, tree, bases)
        }
        "latency-percentile" | "throughput" | "littles-law-check" => {
            load::read(row, &text, item, tree, bases)
        }
        _ => Err(Reason::NotBuilt),
    }
}
