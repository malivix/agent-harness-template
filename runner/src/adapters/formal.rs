//! Read completed, revision-bound records from a trusted proof step.
mod contract;
mod functional;
mod model;
mod outcomes;
mod spec;

use super::tool_reports::{REPORT, text_of};
use super::{Adapter, Evidence, EvidenceFact, LeftOut, Request, Room};
use crate::engine::answer::Reason;
use crate::exit::HarnessError;
use std::path::{Component, Path};

pub(super) const ADAPTER: Formal = Formal;
const FIXTURE: &str = "0000000000000000000000000000000000000000";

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
        let mut answer = Evidence::begin(request, "reports", env!("CARGO_PKG_VERSION"));
        let fixture = super::project_root(request) == Path::new(&request.folder)
            && request.tree.is_empty()
            && request.bases == [FIXTURE];
        let tree = if fixture { FIXTURE } else { &request.tree };
        for row in &request.rows {
            let items = request.items.get(row).map_or(&[][..], Vec::as_slice);
            if items.is_empty() {
                answer
                    .left_out
                    .push(LeftOut::new(row, LeftOut::WHOLE_ROW, Reason::ToolAbsent));
            }
            for item in items {
                let path = Path::new(item.strip_prefix(REPORT).unwrap_or(item));
                match read(row, path, item, tree, &request.bases) {
                    Ok(facts) => {
                        answer
                            .done
                            .entry(row.clone())
                            .or_default()
                            .push(item.clone());
                        answer.facts.extend(facts);
                    }
                    Err(reason) => answer.left_out.push(LeftOut::new(row, item, reason)),
                }
            }
        }
        for probe in &request.probes {
            let path =
                Path::new(&request.folder)
                    .join(&probe.folder)
                    .join(match probe.row.as_str() {
                        "spec-mutant-coverage" => "run.spec.json",
                        "contract-weakened" => "run.contract.json",
                        "symbolic-paths-closed" => "run.symbolic.json",
                        "bounded-proof" => "run.bounds.json",
                        "vacuous-passes" => "run.premise.json",
                        "solver-timeout-share" => "run.queries.json",
                        "proof-stability" => "run.repeats.json",
                        _ => "run.model.json",
                    });
            if let Ok(facts) = read(&probe.row, &path, &probe.id, FIXTURE, &[FIXTURE.into()]) {
                answer.probe_facts.insert(probe.id.clone(), facts);
            }
        }
        Ok(answer)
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
