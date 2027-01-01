//! Compare ordinary test runs within the limits of their recorded events.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{Finding, Reason, Rests, Sides, Value};
use std::collections::BTreeMap;
const COUNTERS: MeasureId = MeasureId("data-races");
const NEST: MeasureId = MeasureId("lock-order-cycles");
const HAND: MeasureId = MeasureId("sync-pair-coverage");
const WAITS: MeasureId = MeasureId("lock-contention");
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
        matches!(
            row,
            MONITOR | STEPS | ORDERS | HAND | WAITS | NEST | COUNTERS
        )
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        tool_reports::findings(view, out, COUNTERS, NAME.0);
        tool_reports::findings(view, out, NEST, NAME.0);
        tool_reports::findings(view, out, MONITOR, NAME.0);
        tool_reports::shares(view, out, WAITS, NAME.0, "wait");
        for row in [STEPS, ORDERS, HAND] {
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

fn units(row: MeasureId) -> &'static [&'static str] {
    match row {
        HAND => &["pairs", "eligible", "unpaired"],
        STEPS => &["first", "second", "steps", "limit_ns"],
        _ => &["schedules", "preemptions", "failed"],
    }
}

fn read_count(value: f64) -> Result<usize, Reason> {
    tool_reports::whole_number(value)
        .and_then(|n| usize::try_from(n).ok())
        .ok_or(Reason::UnknownForm)
}

fn readings(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, row, NAME.0)? else {
        return Ok(());
    };
    let mut sets = BTreeMap::new();
    for fact in report.facts_of(row.0) {
        if row == HAND && fact.unit.is_none() {
            let note = fact.text.as_deref().ok_or(Reason::UnknownForm)?;
            out.finding(HAND, Finding::new(tool_reports::place_of(fact), note));
            continue;
        }
        let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        let unit = units(row)
            .iter()
            .copied()
            .find(|k| Some(*k) == fact.unit.as_deref())
            .ok_or(Reason::UnknownForm)?;
        let place = tool_reports::place_of(fact);
        let value = read_count(fact.value)?;
        let (source, at, values) = sets
            .entry(name)
            .or_insert_with(|| (&fact.item, place.clone(), BTreeMap::new()));
        if *source != &fact.item || *at != place || values.insert(unit, value).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    for (name, (_, place, counts)) in sets {
        let get = |key| counts.get(key).copied().ok_or(Reason::ReportCut);
        if row == HAND {
            if get("unpaired")? > get("eligible")? || counts.len() != 3 {
                return Err(Reason::UnknownForm);
            }
            out.completed_test(HAND, name, counts);
            continue;
        }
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
