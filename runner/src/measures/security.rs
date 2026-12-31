//! Optional checks of message delivery and data preparation.
mod delivery;
#[cfg(test)]
mod tests;
mod training;
#[cfg(test)]
mod training_tests;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::{Notes, answer::Reason, facts::FileText};

pub(super) const UNIT: Checks = Checks;
const NAME: UnitName = UnitName("security");

#[derive(Debug)]
pub(super) struct Checks;
impl Unit for Checks {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == delivery::ROW || row == training::ROW
    }
    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        delivery::note(file, notes)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[delivery::ROW], |out| delivery::answer(view, out));
        out.answer_due(&[training::ROW], |out| {
            view.remaining(|local| training::answer(local, out))
        });
        Ok(())
    }
}

// A missing comparison prevents a newness decision, but it does not
// erase a fact already established from the current revision.
fn bases<'a>(
    view: &View<'a>,
    out: &mut Answers<'_>,
    row: MeasureId,
) -> &'a [crate::engine::Project] {
    match view.bases() {
        Ok(sides) => sides,
        Err(reason) => {
            out.unknown(row, crate::engine::answer::Gap::whole(reason));
            &[]
        }
    }
}
