//! Probes: does the adapter see a fault that is there, and is it silent when there is none?

use std::collections::BTreeMap;
use std::path::Path;

use super::room::random_name;
use super::{Evidence, PlacedProbe, RequestProbe, Room};
use crate::exit::HarnessError;
use crate::measures::{Catalog, Judged, MeasureId, Row, UNITS};
use crate::parsers::facts::{Beside, Case, Expected, RowCases, is_seen};

/// The cases of a row, from the folder of its unit.
macro_rules! cases {
    ($unit:literal: $($row:literal),+ $(,)?) => {
        &[$(($row, include_str!(concat!(
            "../../../fixtures/measures/", $unit, "/", $row, "/cases.toml"
        )))),+]
    };
}

/// The planted cases of the rows that an adapter answers. They are built into the runner, because
/// it asks the adapters of projects that do not have this folder. A new adapter adds its own.
const CASES: &[&[(&str, &str)]] = &[
    cases!("tool_reports":
        "type-and-lint-findings", "formatter-differences", "useless-operations", "type-coverage",
        "match-exhaustiveness"),
    cases!("test_reports":
        "test-pass-gate", "test-time", "requirement-test-links", "threats-with-test",
        "examples-that-run", "broken-properties", "generator-discard-share",
        "generator-label-coverage"),
    cases!("coverage":
        "line-coverage", "error-paths-tested", "function-coverage", "branch-coverage", "crap"),
    cases!("overlay": "fix-red-green", "old-tests-respected"),
];

/// Puts the fault and the look-alike of each row into two folders of `room` with random names.
///
/// # Errors
///
/// When a row has no fixture or a folder cannot be written.
pub fn place_probes(rows: &[MeasureId], room: &Room) -> Result<Vec<PlacedProbe>, HarnessError> {
    let mut placed = Vec::new();
    for row in rows {
        let [fault, lookalike] = planted(row.0)?;
        for (case, is_fault) in [(fault, true), (lookalike, false)] {
            let id = random_name();
            let folder = format!("probe/{id}");
            case.write(&room.folder().join(&folder))?;
            placed.push(PlacedProbe {
                probe: RequestProbe {
                    row: row.0.to_owned(),
                    id,
                    folder,
                },
                is_fault,
            });
        }
    }
    Ok(placed)
}

/// The rows whose fault was not seen or whose look-alike was reported. They are unknown with
/// [`Reason::ProbeFailed`](crate::engine::answer::Reason::ProbeFailed).
///
/// The unit of the row judges a probe as it judges the project. Only the facts of that row in that
/// probe count, so no row vouches for another one.
///
/// # Errors
///
/// When the catalog or a case cannot be read. No row may pass by that.
pub fn failed_rows(
    placed: &[PlacedProbe],
    evidence: &Evidence,
) -> Result<Vec<String>, HarnessError> {
    let catalog = Catalog::load()?;
    let mut failed = Vec::new();
    for own in placed {
        let name = &own.probe.row;
        let row = catalog.find(name).ok_or_else(|| no_case(name))?;
        let [fault, lookalike] = planted(name)?;
        let case = if own.is_fault { fault } else { lookalike };
        // No list is no answer. Only a look-alike that nobody can judge may have none.
        let is_right = match evidence.of_probe(&own.probe) {
            Some(facts) => judge_probe(row, &case, &facts).is_some_and(|judged| {
                case.fault_of(&judged, row.text.claim, Expected::of_probe(own))
                    .is_none()
                    || case.is_unknown && !own.is_fault && !is_seen(&judged, row.text.claim)
            }),
            None => case.is_unknown && !own.is_fault,
        };
        if !is_right && !failed.contains(name) {
            failed.push(name.clone());
        }
    }
    Ok(failed)
}

impl Evidence {
    /// The facts of one probe as an answer about a project. `None` when the adapter said nothing
    /// about it: silence about a look-alike is a list without facts, not a missing list.
    #[must_use]
    pub fn of_probe(&self, probe: &RequestProbe) -> Option<Self> {
        let facts = self.probe_facts.get(&probe.id)?.clone();
        // The head of the answer has no meaning for a probe.
        Some(Self {
            format: 1,
            request: String::new(),
            request_hash: String::new(),
            adapter: self.adapter.clone(),
            tool: String::new(),
            tool_version: String::new(),
            tree: String::new(),
            done: BTreeMap::from([(probe.row.clone(), vec![probe.id.clone()])]),
            more_items: BTreeMap::new(),
            left_out: Vec::new(),
            facts,
            probe_facts: BTreeMap::new(),
            complete: true,
        })
    }
}

fn judge_probe(row: &Row, case: &Case, facts: &Evidence) -> Option<Judged> {
    let entry = UNITS.iter().find(|entry| entry.unit.name() == row.unit)?;
    let beside = Beside {
        evidence: Some(facts),
        ..Beside::NOTHING
    };
    case.judge(row, entry.unit, beside).ok()
}

fn planted(row: &str) -> Result<[Case; 2], HarnessError> {
    let mut all = CASES.iter().copied().flatten();
    let (_, text) = all
        .find(|(name, _)| *name == row)
        .ok_or_else(|| no_case(row))?;
    let languages = RowCases::read(text, Path::new(row))?;
    let mut both = languages
        .into_values()
        .filter_map(|own| Some([own.fault?, own.lookalike?]));
    both.next().ok_or_else(|| no_case(row))
}

fn no_case(row: &str) -> HarnessError {
    HarnessError::Environment {
        what: format!("the row {row} has no planted fault for an adapter"),
        install: "add its cases to `fixtures/measures/`".to_owned(),
    }
}
