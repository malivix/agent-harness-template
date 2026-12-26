//! The unit `fixtures`. Its rows stand in `measures/fixtures.toml`.

use std::path::Path;
use std::sync::Arc;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Finding, Gap, Place, Reason};
use crate::fixture::FixtureState;

/// The unit.
pub(super) const UNIT: Fixtures = Fixtures;

/// Says which rows did not prove that they see their fault.
#[derive(Debug)]
pub(super) struct Fixtures;

impl Unit for Fixtures {
    fn name(&self) -> UnitName {
        UnitName("fixtures")
    }

    fn run(&self, view: &View<'_>, answers: &mut Answers<'_>) -> Result<(), Reason> {
        let row = MeasureId("planted-fault-per-check");
        let report = view.fixtures()?;
        answers.looked(row, report.rows.len() as u64);
        if report.rows.is_empty() {
            answers.unknown(row, Gap::whole(Reason::NoProbe));
        }
        for own in &report.rows {
            let parts = [
                (&own.value, "its planted fault", Reason::NoProbe),
                (&own.limit, "its limit", Reason::LimitNotProven),
            ];
            for (state, what, reason) in parts {
                match state {
                    FixtureState::Failed(text) => {
                        let place = Place::project().named(own.row.0);
                        let text = format!("does not prove {what}: {text}");
                        answers.finding(row, Finding::new(place, text));
                    }
                    // The name of the row, so that people see which one it is.
                    FixtureState::Missing => {
                        let name = Arc::from(Path::new(own.row.0));
                        answers.unknown(row, Gap::file(&name, reason));
                    }
                    FixtureState::Passed | FixtureState::NotNeeded => {}
                }
            }
        }
        Ok(())
    }
}
