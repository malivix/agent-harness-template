//! Operational comparisons from complete recorded windows.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::Reason;
mod lag;
const NAME: UnitName = UnitName("operations");
pub(super) const UNIT: Operations = Operations;
#[derive(Debug)]
pub(super) struct Operations;
impl Unit for Operations {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == lag::ROW
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[lag::ROW], |rows| lag::answer(view, rows));
        Ok(())
    }
}
