//! The unit `declared_tables`. Its rows stand in `measures/declared_tables.toml`.

mod decision;
mod iso;
#[cfg(test)]
mod iso_tests;
mod options;
#[cfg(test)]
mod options_tests;
mod privacy;
#[cfg(test)]
mod privacy_tests;
mod recovery;
#[cfg(test)]
mod recovery_tests;
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::Reason;
#[cfg(test)]
mod tests;

type Check = (
    &'static [MeasureId],
    fn(&View<'_>, &mut Answers<'_>) -> Result<(), Reason>,
);
const CHECKS: &[Check] = &[
    (&[options::GENERAL, options::PAIRS], options::answer),
    (&[decision::ROW], decision::answer),
    (&[iso::ROW], iso::answer),
    (&[privacy::ROW], privacy::answer),
    (&[recovery::QUEUE], recovery::queues),
    (&[recovery::QUORUM], recovery::quorums),
];
/// The unit.
pub(super) const UNIT: Tables = Tables;

#[derive(Debug)]
pub(super) struct Tables;
impl Unit for Tables {
    fn name(&self) -> UnitName {
        UnitName("declared_tables")
    }
    fn builds(&self, row: MeasureId) -> bool {
        CHECKS.iter().any(|(ids, _)| ids.contains(&row))
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for &(ids, check) in CHECKS {
            out.answer_due(ids, |rows| view.remaining(|v| check(v, rows)));
        }
        Ok(())
    }
}
