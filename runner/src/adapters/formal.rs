//! Read completed, revision-bound records from a trusted proof step.
mod contract;
mod functional;
mod model;
mod outcomes;
mod spec;

use super::records::{self, Layout};
use super::tool_reports::text_of;
use super::{Adapter, Evidence, EvidenceFact, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use std::path::{Component, Path};

pub(super) const ADAPTER: Formal = Formal;

#[derive(Clone, Copy, Debug)]
pub(super) struct Formal;

impl Adapter for Formal {
    fn name(&self) -> &'static str {
        "formal"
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
                "spec-mutant-coverage" => "run.spec.json",
                "contract-weakened" => "run.contract.json",
                "symbolic-paths-closed" => "run.symbolic.json",
                "bounded-proof" => "run.bounds.json",
                "vacuous-passes" => "run.premise.json",
                "solver-timeout-share" => "run.queries.json",
                "proof-stability" => "run.repeats.json",
                _ => "run.model.json",
            },
        ))
    }
}

fn valid_target(name: &str, path: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'_')
        && !path.is_empty()
        && !path.chars().any(char::is_control)
        && Path::new(path)
            .components()
            .all(|c| matches!(c, Component::Normal(_)))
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
    if tree.is_empty() {
        return Err(Reason::OtherTree);
    }
    match row {
        "spec-mutant-coverage" => spec::read(&text, item, tree),
        "contract-weakened" => contract::read(&text, item, tree, bases),
        "symbolic-paths-closed" | "bounded-proof" | "vacuous-passes" => {
            functional::read(row, &text, item, tree, bases)
        }
        "solver-timeout-share" | "proof-stability" => outcomes::read(row, &text, item, tree, bases),
        "model-states-explored" | "dead-model-actions" => {
            model::read(row, &text, item, tree, bases)
        }
        _ => Err(Reason::UnknownForm),
    }
}
