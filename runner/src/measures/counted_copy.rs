//! Match each changed function against a complete recording.
use super::changed::change_of;
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{Amount, Finding, Gap, LineRange, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{FunctionFlags, PathClass};
use std::collections::BTreeMap;

pub(super) const UNIT: CountedCopy = CountedCopy;
const NAME: &str = "counted_copy";
const BASIS: MeasureId = MeasureId("basis-path-coverage");
const PATHS: MeasureId = MeasureId("path-coverage");

#[derive(Debug)]
pub(super) struct CountedCopy;
impl Unit for CountedCopy {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }
    fn builds(&self, row: MeasureId) -> bool {
        matches!(row, PATHS | BASIS)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for row in [PATHS, BASIS] {
            if let Err(why) = report(view, out, row) {
                out.unknown(row, Gap::whole(why));
            }
        }
        Ok(())
    }
}

fn report(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(evidence) = tool_reports::evidence(view, out, row, NAME) else {
        return Ok(());
    };
    if row == PATHS && evidence.left_out_of(row.0).next().is_some() {
        return Ok(());
    }
    let mut seen = BTreeMap::new();
    let mut totals = BTreeMap::new();
    let done: std::collections::BTreeSet<_> =
        evidence.done.get(row.0).into_iter().flatten().collect();
    for fact in evidence.facts_of(row.0).filter(|f| done.contains(&f.item)) {
        let (Some(path), Some(line), Some(name)) = (&fact.path, fact.line, &fact.name) else {
            return Err(Reason::UnknownForm);
        };
        if fact.unit.as_deref() == Some("all") {
            if totals
                .insert((&fact.item, path.as_str(), line, name.as_str()), fact.value)
                .is_some()
            {
                return Err(Reason::UnclearLink);
            }
            continue;
        }
        if seen
            .insert((path.as_str(), line, name.as_str()), fact)
            .is_some()
        {
            return Err(Reason::UnclearLink);
        }
    }
    let head = view.head();
    for record in head.records() {
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if file.class != PathClass::Product {
            continue;
        }
        let Some(change) = change_of(view.sources(), &file.path) else {
            continue;
        };
        view.work().draw(1 + record.functions.len() as u64)?;
        let path = file.path.to_str().ok_or(Reason::Unreadable)?;
        for function in &record.functions {
            let flags = function.flags;
            if flags.has(FunctionFlags::TEST)
                || flags.has(FunctionFlags::NO_BODY)
                || (change.removed.is_empty() && !change.touches(function.lines))
            {
                continue;
            }
            let line = function.lines.first;
            let name = head.name(function.name);
            let place = Place::lines(&file.path, LineRange::one(line)).named(name);
            let Some(fact) = seen.remove(&(path, line, name)) else {
                out.unknown(row, place.gap(Reason::NotReported));
                continue;
            };
            let total = totals.remove(&(&fact.item, path, line, name));
            // A deletion in the old file need not touch a line in the new
            // one. Never attribute a missing route on that evidence alone.
            if !change.touches(function.lines) && (row != PATHS || fact.value != 0.0) {
                out.unknown(row, place.gap(Reason::UnclearLink));
                continue;
            }
            answer(row, out, place, fact, total)?;
        }
    }
    if !seen.is_empty() || !totals.is_empty() {
        out.unknown(row, Gap::whole(Reason::OtherTree));
    }
    Ok(())
}

fn answer(
    row: MeasureId,
    out: &mut Answers<'_>,
    place: Place,
    fact: &crate::adapters::EvidenceFact,
    total: Option<f64>,
) -> Result<(), Reason> {
    let value = tool_reports::whole_number(fact.value).ok_or(Reason::UnknownForm)?;
    if row == BASIS {
        let whole = total
            .and_then(tool_reports::whole_number)
            .ok_or(Reason::UnknownForm)?;
        if value == 0 || value > whole || fact.unit.as_deref() != Some("rank") {
            return Err(Reason::UnknownForm);
        }
        let share = Amount::Share { part: value, whole };
        out.value(row, place, Sides::head(Value::exact(share)), Rests::OnPlace);
        return Ok(());
    }
    let missing = value;
    if missing > 0 {
        let text = fact.text.clone().ok_or(Reason::UnknownForm)?;
        let mut finding = Finding::new(place, text);
        finding.sides = Sides::head(Value::count(missing));
        out.finding(PATHS, finding);
    }

    Ok(())
}
