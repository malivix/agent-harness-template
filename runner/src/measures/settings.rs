//! Settings and operational names that connect product files.
mod early;
mod keys;
mod stale;
#[cfg(test)]
mod tests;
mod undeclared;
mod watch;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::FileText;

pub(super) const UNIT: Settings = Settings;
const NAME: UnitName = UnitName("settings");
#[derive(Debug)]
pub(super) struct Settings;

impl Unit for Settings {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == watch::ROW || row == early::ROW || row == undeclared::ROW || row == stale::ROW
    }
    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        watch::note(file, notes)?;
        keys::note(file, notes)?;
        stale::note(file, notes)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[early::ROW], |rows| early::answer(view, rows));
        out.answer_due(&[undeclared::ROW], |rows| undeclared::answer(view, rows));
        out.answer_due(&[stale::ROW], |rows| {
            stale::answer(view, rows, crate::clock::now())
        });
        out.answer_due(&[watch::ROW], |rows| watch::answer(view, rows));
        Ok(())
    }
}
#[cfg(test)]
mod early_tests;
#[cfg(test)]
mod stale_tests;
#[cfg(test)]
mod undeclared_tests;
