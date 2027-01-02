//! Operational comparisons from complete recorded windows.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::Reason;
mod lag;
mod letters;
mod windows;
const NAME: UnitName = UnitName("operations");
pub(super) const UNIT: Operations = Operations;
#[derive(Debug)]
pub(super) struct Operations;
impl Unit for Operations {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == lag::ROW || row == letters::ROW || windows::ROWS.contains(&row)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[lag::ROW], |rows| lag::answer(view, rows));
        out.answer_due(&[letters::ROW], |rows| letters::answer(view, rows));
        for &row in windows::ROWS {
            out.answer_due(&[row], |rows| windows::answer(view, rows, row));
        }
        Ok(())
    }
}
