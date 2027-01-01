//! The `Trial` type.

use std::collections::BTreeMap;
use std::path::Path;

use serde::Deserialize;

use super::near::are_near;
use super::{FixtureReport, FixtureResult, FixtureState, unreadable};
use crate::adapters::{ADAPTERS, Evidence, Request, Room};
use crate::engine::answer::{Newness, Outcome, Reason};
use crate::engine::facts::FactGroup;
use crate::exit::HarnessError;
use crate::measures::{Catalog, Judged, LimitKind, MeasureId, Row, Scope, Unit};
use crate::parsers::facts::{Beside, Case, Expected, RowCases};
use crate::scaffold::lock;
use crate::sync;

/// A row that has to prove itself.
#[derive(Debug)]
pub(super) struct Trial<'a> {
    pub(super) row: &'a Row,
    pub(super) unit: &'a dyn Unit,
    /// Where the reports for an adapter are written.
    pub(super) room: &'a Room,
    pub(super) catalog: &'a Catalog,
}

impl Trial<'_> {
    /// It finds the fault with the right value and is silent on the look-alike.
    pub(super) fn value(&self, cases: Option<&RowCases>) -> FixtureState {
        let both = cases.and_then(|own| own.fault.as_ref().zip(own.lookalike.as_ref()));
        let Some((fault, lookalike)) = both else {
            return FixtureState::Missing;
        };
        let result = self
            .check(fault, "the fault", Expected::Alarm)
            .and_then(|_| self.check(lookalike, "the look-alike", Expected::Silence));
        state(result.map(|_| ()))
    }

    /// One case is beyond the limit, and another one just misses it.
    pub(super) fn limit(&self, cases: Option<&RowCases>) -> FixtureState {
        let both = cases.and_then(|own| own.beyond.as_ref().zip(own.within.as_ref()));
        let Some((beyond, within)) = both else {
            return FixtureState::Missing;
        };
        if within.is_unknown {
            let text = "a case that is unknown does not just miss a limit";
            return FixtureState::Failed(text.to_owned());
        }
        let result = self
            .check(beyond, "beyond the limit", Expected::Alarm)
            .and_then(|over| {
                let under = self.check(within, "inside of the limit", Expected::Silence)?;
                if are_near([beyond, within], [&over, &under]) {
                    Ok(())
                } else {
                    Err("the two sides of the limit are too far from each other".to_owned())
                }
            });
        state(result)
    }

    fn check(&self, case: &Case, what: &str, wanted: Expected) -> Result<Judged, String> {
        let judged = self
            .judge(case)
            .map_err(|error| format!("{what}: {error}"))?;
        match case.fault_of(&judged, self.row.text.claim, wanted) {
            Some(text) => Err(format!("{what}: {text}")),
            None if wanted == Expected::Alarm && self.is_in_doubt(case, &judged) => Err(format!(
                "{what}: nobody can say whether it is new, so no run ever shows it as worse"
            )),
            None => Ok(judged),
        }
    }

    /// True when a finding waits for a base that the row does not need or that the case has.
    fn is_in_doubt(&self, case: &Case, judged: &Judged) -> bool {
        let needs_base = self.row.text.limit.kind == LimitKind::New;
        let has_base = case.base.is_some() || case.files.keys().any(|name| name.contains(".base."));
        let found = match &judged.outcome {
            Outcome::Found { rows, .. } => rows.as_slice(),
            Outcome::Clear { .. }
            | Outcome::Unchanged { .. }
            | Outcome::NoneNew { .. }
            | Outcome::Unknown { .. }
            | Outcome::NotHere => &[],
        };
        let mut newness = found.iter().map(|(_, newness)| newness);
        (has_base || !needs_base) && newness.any(|own| matches!(own, Newness::NotKnown(_)))
    }

    pub(super) fn judge(&self, case: &Case) -> Result<Judged, String> {
        let is_answered = self.row.text.scope == Scope::Evidence || self.row.id.0 == "honest-proof";
        let evidence = is_answered.then(|| self.ask(case)).transpose()?;
        let fixtures = case.files.get("fixtures.toml");
        let fixtures = fixtures.map(|text| self.report(text)).transpose()?;
        let folder = self.room.folder().join("case");
        let is_placed = self.row.facts.has(FactGroup::Settings);
        let base = is_placed
            .then(|| place(case, &folder, self.room))
            .transpose();
        let base = base.map_err(|error| error.to_string())?.flatten();
        let beside = Beside {
            disk: is_placed.then_some((folder.as_path(), base.as_deref())),
            evidence: evidence.as_ref(),
            fixtures: fixtures.as_ref().ok_or(Reason::NoProbe),
            ..Beside::NOTHING
        };
        let judged = case.judge(self.row, self.unit, beside);
        judged.map_err(|reason| reason.text().to_owned())
    }

    /// The answer of the built-in adapter to the reports of the case, checked as in a run.
    fn ask(&self, case: &Case) -> Result<Evidence, String> {
        let unit = self.unit.name();
        let adapter = ADAPTERS.iter().find(|adapter| adapter.name() == unit.0);
        let adapter = adapter.ok_or_else(|| format!("there is no adapter `{unit}`"))?;
        let folder = self.room.folder().join("case");
        empty(&folder).map_err(|error| error.to_string())?;
        case.write(&folder).map_err(|error| error.to_string())?;
        let names = case.files.keys().map(Path::new);
        let is_report = |path: &&Path| {
            let name = path.to_string_lossy();
            path.parent() == Some(Path::new(""))
                && !name.contains(".base.")
                && !name.ends_with(".toml")
        };
        let reports = names.filter(is_report);
        let mut items: Vec<String> = reports
            .map(|path| format!("report:{}", folder.join(path).display()))
            .collect();
        items.extend(case.items.iter().cloned());
        let row = self.row.id.0.to_owned();
        let request = Request {
            format: 1,
            id: self.room.label().to_owned(),
            adapter: unit.0.to_owned(),
            tree: String::new(),
            bases: vec!["0".repeat(40)],
            changed: Vec::new(),
            rows: vec![row.clone()],
            items: BTreeMap::from([(row, items)]),
            probes: Vec::new(),
            seed: 1,
            deadline_s: 60,
            folder: folder.to_string_lossy().into_owned(),
            label: self.room.label().to_owned(),
        };
        let answer = adapter.run(&request, self.room);
        let answer = answer.map_err(|error| error.to_string())?;
        Ok(answer.checked(&request, &[]))
    }

    /// The hand-made report of a case for the row that looks at the fixtures themselves.
    fn report(&self, text: &str) -> Result<FixtureReport, String> {
        let states: BTreeMap<String, States> =
            toml::from_str(text).map_err(|error| error.message().to_owned())?;
        let rows = states.into_iter().map(|(name, own)| {
            let row: MeasureId = self.catalog.find(&name).map(|row| row.id).ok_or(name)?;
            Ok(FixtureResult {
                row,
                value: made(own.value),
                limit: made(own.limit),
            })
        });
        Ok(FixtureReport {
            rows: rows.collect::<Result<_, String>>()?,
        })
    }
}

/// Puts the files of a case into `folder`, in a repository when it has a base, and gives the commit
/// of that.
fn place(case: &Case, folder: &Path, room: &Room) -> Result<Option<String>, HarnessError> {
    empty(folder)?;
    let base = case.base.as_ref().map(|files| {
        let before = Case {
            files: files.clone(),
            ..Case::default()
        };
        before.write(folder)?;
        let commit = room.repository(folder)?;
        for name in files.keys().filter(|name| !case.files.contains_key(*name)) {
            let path = lock::checked_file(folder, name)?;
            std::fs::remove_file(path).map_err(|error| unreadable(folder, &error))?;
        }
        Ok(commit)
    });
    let base = base.transpose()?;
    case.write(folder)?;
    if case.is_synced {
        let mut outputs = sync::render(folder)?;
        outputs.retain(|output| !output.whole || !case.files.contains_key(&output.path));
        sync::write(folder, &outputs)?;
    }
    Ok(base)
}

fn empty(folder: &Path) -> Result<(), HarnessError> {
    match std::fs::remove_dir_all(folder) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
            Err(unreadable(folder, &error))
        }
        Ok(()) | Err(_) => Ok(()),
    }
}

/// The states of a row in `fixtures.toml`: `passed`, `missing`, or what failed.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct States {
    value: String,
    limit: String,
}

fn made(word: String) -> FixtureState {
    match word.as_str() {
        "passed" => FixtureState::Passed,
        "missing" => FixtureState::Missing,
        _ => FixtureState::Failed(word),
    }
}

fn state(result: Result<(), String>) -> FixtureState {
    match result {
        Ok(()) => FixtureState::Passed,
        Err(text) => FixtureState::Failed(text),
    }
}
