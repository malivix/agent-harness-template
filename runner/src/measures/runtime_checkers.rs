//! Compare ordinary test runs within the limits of their recorded events.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{Finding, Reason, Rests, Sides, Value};
use std::collections::BTreeMap;
const ORDERS: MeasureId = MeasureId("schedules-explored");
const STEPS: MeasureId = MeasureId("event-loop-slow-steps");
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
        matches!(row, MONITOR | STEPS | ORDERS)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        tool_reports::findings(view, out, MONITOR, NAME.0);
        for row in [STEPS, ORDERS] {
            out.answer_due(&[row], |out| readings(view, out, row));
        }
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

fn readings(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(report) = tool_reports::evidence(view, out, row, NAME.0) else {
        return Ok(());
    };
    view.work().draw(report.facts.len() as u64)?;
    let mut sets = BTreeMap::new();
    for fact in report.facts_of(row.0) {
        let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        let keys: &[&str] = if row == STEPS {
            &["first", "second", "steps", "limit_ns"]
        } else {
            &["schedules", "preemptions", "failed"]
        };
        let unit = keys
            .iter()
            .copied()
            .find(|k| Some(*k) == fact.unit.as_deref())
            .ok_or(Reason::UnknownForm)?;
        let place = tool_reports::place_of(fact);
        let value = tool_reports::whole_number(fact.value)
            .and_then(|n| usize::try_from(n).ok())
            .ok_or(Reason::UnknownForm)?;
        let (source, at, values) = sets
            .entry(name)
            .or_insert_with(|| (&fact.item, place.clone(), BTreeMap::new()));
        if *source != &fact.item || *at != place || values.insert(unit, value).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    for (name, (_, place, counts)) in sets {
        let get = |key| counts.get(key).copied().ok_or(Reason::ReportCut);
        if row == ORDERS {
            let (n, bound, failed) = (get("schedules")?, get("preemptions")?, get("failed")?);
            if n == 0 || failed > n {
                return Err(Reason::UnknownForm);
            }
            if failed > 0 || bound < 2 {
                let summary =
                    format!("{failed} of {n} schedules failed at a preemption bound of {bound}");
                let detail = if bound < 2 {
                    format!("{summary}. The model needs a bound of at least two")
                } else {
                    summary
                };
                out.finding(ORDERS, Finding::new(place, detail));
            }
            out.completed_test(ORDERS, name, counts);
            continue;
        }
        let (a, b, n, limit) = (
            get("first")?,
            get("second")?,
            get("steps")?,
            get("limit_ns")?,
        );
        if n == 0 || limit == 0 || a > n || b > n {
            return Err(Reason::UnknownForm);
        }
        if a == 0 || b == 0 {
            out.informational_by_default(STEPS, &place);
        }
        out.explain(
            STEPS,
            &place,
            format!("Steps over {limit} ns in two runs of {n} steps each were {a} and {b}"),
        );
        out.value(
            STEPS,
            place,
            Sides::head(Value::count((a + b) as u64)),
            Rests::OnPlace,
        );
        out.completed_test(STEPS, name, counts);
    }
    Ok(())
}
