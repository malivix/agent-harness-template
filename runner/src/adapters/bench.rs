//! Benchmark results produced by a trusted step. Never execute a benchmark here.
mod clocks;
mod counts;
mod memory;
mod numbers;
use super::records::{self, Layout};
use super::tool_reports::text_of;
use super::{Adapter, Evidence, EvidenceFact, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use std::path::Path;

pub(super) const ADAPTER: Bench = Bench;
#[derive(Clone, Copy, Debug)]
pub(super) struct Bench;

impl Adapter for Bench {
    fn name(&self) -> &'static str {
        "bench"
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
                "growth-exponent" => "run.exponent.json",
                "paired-time-ratio" => "run.paired.json",
                "speed-up-scaling" => "run.scaling.json",
                "numeric-error" => "run.numeric.json",
                "allocations-per-operation" => "run.allocations.json",
                "peak-memory" => "run.peak.json",
                _ => "run.work.json",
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
        "work-count-change" | "growth-exponent" => counts::read(row, &text, item, tree, bases),
        "allocations-per-operation" => memory::allocations(&text, item, tree, bases),
        "peak-memory" => memory::memory(&text, item, tree, bases),
        "numeric-error" => numbers::read(&text, item, tree, bases),
        "paired-time-ratio" | "speed-up-scaling" => clocks::read(row, &text, item, tree, bases),
        _ => Err(Reason::UnknownForm),
    }
}
