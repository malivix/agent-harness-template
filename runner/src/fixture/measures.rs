//! Runs each row on its planted fault and on its look-alike.
//!
//! The cases of a row stand in `fixtures/measures/<unit>/<row>/cases.toml` of the repository of the
//! runner, by language:
//!
//! ```toml
//! [rust.fault]
//! files = { "src/a.rs" = "fn a() {}" }
//! found = ["src/a.rs:1 a = 1"]
//! [rust.lookalike]
//! files = { "src/a.rs" = "fn b() {}" }
//! ```
//!
//! `beyond` and `within` are the two sides of the limit. The word `any` replaces the languages for
//! a row that an adapter answers, because then the reports are the input and not the code.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use super::{FixtureReport, FixtureResult, FixtureState, planted};
use crate::adapters::Room;
use crate::exit::HarnessError;
use crate::measures::{Catalog, Row, Scope, UnitEntry};
use crate::parsers::facts::RowCases;

mod near;
mod trial;

use trial::Trial;

/// Runs the cases that are built into the runner for the rows of `units`.
///
/// # Errors
///
/// When there is no place to run them.
pub fn run_planted(units: &[UnitEntry]) -> Result<FixtureReport, HarnessError> {
    let read = |unit: &str, row: &str| Ok(planted(unit, row).map(str::to_owned));
    run_cases(units, &read)
}

/// The same with the cases in `folder`, which holds one folder for each unit and in it one for each
/// row. Only for a folder of the runner itself: a case can start programs.
///
/// # Errors
///
/// When `folder` cannot be read.
#[cfg(test)]
fn run_fixtures(units: &[UnitEntry], folder: &Path) -> Result<FixtureReport, HarnessError> {
    std::fs::read_dir(folder).map_err(|error| unreadable(folder, &error))?;
    let read = |unit: &str, row: &str| {
        let path = path_of(folder, unit, row);
        match std::fs::read_to_string(&path) {
            Ok(text) => Ok(Some(text)),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(unreadable(&path, &error)),
        }
    };
    run_cases(units, &read)
}

fn path_of(folder: &Path, unit: &str, row: &str) -> PathBuf {
    folder.join(unit).join(row).join("cases.toml")
}

/// Gives the text of the cases of a row of a unit, or `None` when it has none.
type Read<'a> = &'a dyn Fn(&str, &str) -> Result<Option<String>, HarnessError>;

fn run_cases(units: &[UnitEntry], read: Read<'_>) -> Result<FixtureReport, HarnessError> {
    let catalog = Catalog::load()?;
    let room = Room::open(&std::env::temp_dir())?;
    let mut report = FixtureReport::default();
    for entry in units {
        let name = entry.unit.name();
        for row in catalog.of_unit(name).filter(|row| row.is_built()) {
            let trial = Trial {
                row,
                unit: entry.unit,
                room: &room,
                catalog: &catalog,
            };
            let path = path_of(Path::new("fixtures/measures"), name.0, row.id.0);
            let (value, limit) = match read(name.0, row.id.0)? {
                Some(text) => match RowCases::read(&text, &path) {
                    Ok(cases) => prove(&trial, &cases),
                    Err(error) => {
                        let failed = FixtureState::Failed(error.to_string());
                        (failed.clone(), failed)
                    }
                },
                None => (FixtureState::Missing, FixtureState::Missing),
            };
            let has_limit = row.text.limit_test.is_some();
            report.rows.push(FixtureResult {
                row: row.id,
                value,
                limit: if has_limit {
                    limit
                } else {
                    FixtureState::NotNeeded
                },
            });
        }
    }
    Ok(report)
}

/// The state of the value and of the limit. Every language must do both.
fn prove(trial: &Trial<'_>, cases: &BTreeMap<String, RowCases>) -> (FixtureState, FixtureState) {
    let (mut value, mut limit) = (FixtureState::Passed, FixtureState::Passed);
    for language in languages(trial.row, cases) {
        let own = cases.get(language);
        value = worse(value, trial.value(own), language);
        limit = worse(limit, trial.limit(own), language);
    }
    // A misspelled language would never be run.
    let known = languages(trial.row, cases);
    if let Some(other) = cases.keys().find(|name| !known.contains(&name.as_str())) {
        value = FixtureState::Failed(format!("the row does not name the language `{other}`"));
    }
    (value, limit)
}

/// The languages that need cases.
fn languages<'a>(row: &'a Row, cases: &BTreeMap<String, RowCases>) -> Vec<&'a str> {
    if row.text.scope == Scope::Evidence && cases.contains_key(RowCases::ANY) {
        return vec![RowCases::ANY];
    }
    row.text.languages.iter().map(String::as_str).collect()
}

/// A failure counts more than a missing case, and that more than a pass.
fn worse(old: FixtureState, new: FixtureState, language: &str) -> FixtureState {
    match (old, new) {
        (FixtureState::Failed(text), _) => FixtureState::Failed(text),
        (_, FixtureState::Failed(text)) => FixtureState::Failed(format!("{language}: {text}")),
        (FixtureState::Missing, _) | (_, FixtureState::Missing) => FixtureState::Missing,
        (old, _) => old,
    }
}

fn unreadable(path: &Path, error: &std::io::Error) -> HarnessError {
    HarnessError::Environment {
        what: format!("cannot read the fixtures in {}: {error}", path.display()),
        install: "run it in a checkout with `fixtures/measures/`".to_owned(),
    }
}

#[cfg(test)]
mod tests;
