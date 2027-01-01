//! Compare only runs with matching workloads and counters.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::adapters::EvidenceFact;
use crate::engine::answer::{Amount, BaseValue, Reason, Rests, Sides, Value};
use std::collections::BTreeMap;

const TIME: MeasureId = MeasureId("paired-time-ratio");
const SCALE: MeasureId = MeasureId("speed-up-scaling");
const NUMBER: MeasureId = MeasureId("numeric-error");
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
        matches!(row, GROWTH | WORK | PEAK | ALLOC | NUMBER | TIME | SCALE)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for row in [GROWTH, WORK, PEAK, ALLOC, NUMBER, TIME, SCALE] {
            out.answer_due(&[row], |out| readings(view, out, row));
        }
        Ok(())
    }
}

fn readings(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let reports = tool_reports::for_grouping(view, out, row, NAME.0)?;
    let mut names = BTreeMap::new();
    for fact in reports
        .into_iter()
        .flat_map(|report| report.facts_of(row.0))
    {
        let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        names.entry(name).or_insert_with(Vec::new).push(fact);
    }
    for (name, group) in names {
        let (fact, high) = parts(row, &group)?;
        let place = tool_reports::place_of(fact);
        let unit = fact.unit.as_deref().ok_or(Reason::UnknownForm)?;
        if matches!((row, unit), (TIME, "lower") | (SCALE, "speed")) {
            if !fact.value.is_finite() || fact.value <= 0.0 || fact.base.is_some() {
                return Err(Reason::UnknownForm);
            }
            let note = fact.text.clone().ok_or(Reason::UnknownForm)?;
            out.explain(row, &place, note);
            out.value(
                row,
                place,
                Sides::head(Value::exact(Amount::Number(fact.value))),
                Rests::OnPlace,
            );
            continue;
        }
        let value = |number: f64, upper: Option<f64>| match (row, unit) {
            (NUMBER, "steps" | "over_budget" | "within_budget") => distance(number, upper),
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
        let head = value(fact.value, high.map(|f| f.value))?;
        let old = value(
            fact.base.ok_or(Reason::NoBaseReport)?,
            high.and_then(|f| f.base),
        )?;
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
        if matches!(unit, "bytes" | "within_budget") {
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

fn parts<'a>(
    row: MeasureId,
    group: &[&'a EvidenceFact],
) -> Result<(&'a EvidenceFact, Option<&'a EvidenceFact>), Reason> {
    match group {
        [one] if row != NUMBER => Ok((one, None)),
        [first, second]
            if row == NUMBER
                && first.item == second.item
                && tool_reports::place_of(first) == tool_reports::place_of(second) =>
        {
            let (low, high) = if first.unit.as_deref() == Some("high") {
                (second, first)
            } else {
                (first, second)
            };
            if high.unit.as_deref() != Some("high") {
                return Err(Reason::ReportCut);
            }
            Ok((low, Some(high)))
        }
        _ => Err(Reason::UnclearLink),
    }
}

fn distance(low: f64, high: Option<f64>) -> Result<Value, Reason> {
    let half = |v| {
        tool_reports::whole_number(v)
            .filter(|n| u32::try_from(*n).is_ok())
            .ok_or(Reason::UnknownForm)
    };
    Ok(Value::count(
        (half(high.ok_or(Reason::ReportCut)?)? << 32) | half(low)?,
    ))
}
