//! Compare ordinary test runs within the limits of their recorded events.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::Reason;
const MONITOR: MeasureId = MeasureId("runtime-monitor");
const NAME: UnitName = UnitName("runtime_checkers");

pub(super) const UNIT: Runtime = Runtime;
#[derive(Debug)]
pub(super) struct Runtime;
impl Unit for Runtime {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == MONITOR
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        tool_reports::findings(view, out, MONITOR, NAME.0);
        out.answer_due(&[MONITOR], |out| pending(view, out));
        Ok(())
    }
}
fn pending(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let report = view.evidence(NAME.0)?;
    view.work().draw(report.facts.len() as u64)?;
    for fact in report.facts_of(MONITOR.0) {
        if fact.unit.as_deref() == Some("pending") {
            out.unknown(
                MONITOR,
                tool_reports::place_of(fact).gap(Reason::PendingEvent),
            );
        }
    }
    Ok(())
}
