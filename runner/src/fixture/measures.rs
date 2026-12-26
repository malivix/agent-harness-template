//! Runs each row on its planted fault and on its look-alike.
//!
//! The cases of a row stand in `<folder>/<unit>/<row>/cases.toml`, by language:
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
use std::path::Path;

use super::{FixtureReport, FixtureResult, FixtureState};
use crate::adapters::Room;
use crate::exit::HarnessError;
use crate::measures::{Catalog, Row, Scope, UnitEntry};
use crate::parsers::facts::RowCases;

mod near;
mod trial;

use trial::Trial;

/// Runs the fixtures of `units`. `folder` holds one folder for each unit and in it one for each
/// row.
///
/// # Errors
///
/// When `folder` cannot be read.
pub fn run_fixtures(units: &[UnitEntry], folder: &Path) -> Result<FixtureReport, HarnessError> {
    std::fs::read_dir(folder).map_err(|error| unreadable(folder, &error))?;
    let catalog = Catalog::load()?;
    let room = Room::open(&std::env::temp_dir())?;
    let mut report = FixtureReport::default();
    for entry in units {
        let name = entry.unit.name();
        for row in catalog.of_unit(name).filter(|row| row.is_built()) {
            let path = folder.join(name.0).join(row.id.0).join("cases.toml");
            let trial = Trial {
                row,
                unit: entry.unit,
                room: &room,
                catalog: &catalog,
            };
            let (value, limit) = match std::fs::read_to_string(&path) {
                Ok(text) => match RowCases::read(&text, &path) {
                    Ok(cases) => prove(&trial, &cases),
                    Err(error) => {
                        let failed = FixtureState::Failed(error.to_string());
                        (failed.clone(), failed)
                    }
                },
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    (FixtureState::Missing, FixtureState::Missing)
                }
                Err(error) => return Err(unreadable(&path, &error)),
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
