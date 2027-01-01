//! The unit `declared_tables`. Its rows stand in `measures/declared_tables.toml`.

mod decision;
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

/// The unit.
pub(super) const UNIT: Tables = Tables;

#[derive(Debug)]
pub(super) struct Tables;
impl Unit for Tables {
    fn name(&self) -> UnitName {
        UnitName("declared_tables")
    }
    fn builds(&self, row: MeasureId) -> bool {
        matches!(
            row,
            decision::ROW | privacy::ROW | recovery::QUEUE | recovery::QUORUM
        )
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[decision::ROW], |rows| {
            view.remaining(|v| decision::answer(v, rows))
        });
        out.answer_due(&[privacy::ROW], |rows| {
            view.remaining(|v| privacy::answer(v, rows))
        });
        out.answer_due(&[recovery::QUEUE], |rows| {
            view.remaining(|v| recovery::queues(v, rows))
        });
        out.answer_due(&[recovery::QUORUM], |rows| {
            view.remaining(|v| recovery::quorums(v, rows))
        });
        Ok(())
    }
}
