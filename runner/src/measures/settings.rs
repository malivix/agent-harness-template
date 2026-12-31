//! Settings and operational names that connect product files.
#[cfg(test)]
mod tests;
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
        row == watch::ROW
    }
    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        watch::note(file, notes)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[watch::ROW], |rows| watch::answer(view, rows));
        Ok(())
    }
}
