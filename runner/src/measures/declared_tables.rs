//! The unit `declared_tables`. Its rows stand in `measures/declared_tables.toml`.

mod decision;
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
        row == decision::ROW
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[decision::ROW], |rows| {
            view.remaining(|v| decision::answer(v, rows))
        });
        Ok(())
    }
}
