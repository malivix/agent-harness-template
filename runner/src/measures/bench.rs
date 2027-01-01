//! Compare only runs with matching workloads and counters.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{Amount, BaseValue, Reason, Rests, Sides, Value};
use std::collections::{BTreeMap, BTreeSet};

const PEAK: MeasureId = MeasureId("peak-memory");
const ALLOC: MeasureId = MeasureId("allocations-per-operation");
const GROWTH: MeasureId = MeasureId("growth-exponent");
const WORK: MeasureId = MeasureId("work-count-change");
const NAME: UnitName = UnitName("bench");

pub(super) const UNIT: Bench = Bench;
#[derive(Debug)]
pub(super) struct Bench;
impl Unit for Bench {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        matches!(row, GROWTH | WORK | PEAK | ALLOC)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for row in [GROWTH, WORK, PEAK, ALLOC] {
            out.answer_due(&[row], |out| readings(view, out, row));
        }
        Ok(())
    }
}

fn readings(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let reports = tool_reports::for_grouping(view, out, row, NAME.0)?;
    let mut names = BTreeSet::new();
    for fact in reports
        .into_iter()
        .flat_map(|report| report.facts_of(row.0))
    {
        let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        if !names.insert(name) {
            return Err(Reason::UnclearLink);
        }
        let place = tool_reports::place_of(fact);
        let unit = fact.unit.as_deref().ok_or(Reason::UnknownForm)?;
        let value = |number: f64| match (row, unit) {
            (GROWTH, "slope") | (ALLOC, "rate") if number.is_finite() => {
                Ok(Value::exact(Amount::Number(number)))
            }
            (WORK, "count" | "overlap")
            | (PEAK, "over" | "bytes" | "over_budget" | "within_budget") => {
                tool_reports::whole_number(number)
                    .map(Value::count)
                    .ok_or(Reason::UnknownForm)
            }
            _ => Err(Reason::UnknownForm),
        };
        let head = value(fact.value)?;
        let old = value(fact.base.ok_or(Reason::NoBaseReport)?)?;
        let base = if unit == "overlap" {
            BaseValue::Unknown(Reason::VariableWork)
        } else {
            BaseValue::same(old)
        };
        let note = fact.text.clone().ok_or(Reason::UnknownForm)?;
        if matches!(unit, "over_budget" | "within_budget") {
            out.completed_test(
                row,
                name,
                BTreeMap::from([("limit_exceeded", usize::from(unit == "over_budget"))]),
            );
        }
        if row == PEAK && matches!(unit, "bytes" | "within_budget") {
            out.informational_by_default(row, &place);
        }
        out.explain(row, &place, note);
        out.value(
            row,
            place,
            Sides {
                head,
                bases: vec![base],
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}
