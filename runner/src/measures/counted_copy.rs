//! Match each changed function against a complete recording.
use super::changed::change_of;
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{Finding, Gap, LineRange, Place, Reason, Sides, Value};
use crate::engine::facts::{FunctionFlags, PathClass};
use std::collections::BTreeMap;

pub(super) const UNIT: CountedCopy = CountedCopy;
const NAME: &str = "counted_copy";
const PATHS: MeasureId = MeasureId("path-coverage");

#[derive(Debug)]
pub(super) struct CountedCopy;
impl Unit for CountedCopy {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == PATHS
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        let Some(evidence) = tool_reports::evidence(view, out, PATHS, NAME) else {
            return Ok(());
        };
        if evidence.left_out_of(PATHS.0).next().is_some() {
            return Ok(());
        }
        let mut seen = BTreeMap::new();
        for fact in evidence.facts_of(PATHS.0) {
            let (Some(path), Some(line), Some(name)) = (&fact.path, fact.line, &fact.name) else {
                return Err(Reason::UnknownForm);
            };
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
                    out.unknown(PATHS, place.gap(Reason::NotReported));
                    continue;
                };
                let missing = tool_reports::whole_number(fact.value).ok_or(Reason::UnknownForm)?;
                // Removed lines refer to the old file. A missing recording in
                // that file cannot be excused by the lack of new lines.
                if missing > 0 && change.touches(function.lines) {
                    let text = fact.text.clone().ok_or(Reason::UnknownForm)?;
                    let mut finding = Finding::new(place, text);
                    finding.sides = Sides::head(Value::count(missing));
                    out.finding(PATHS, finding);
                } else if missing > 0 {
                    out.unknown(PATHS, place.gap(Reason::UnclearLink));
                }
            }
        }
        if !seen.is_empty() {
            out.unknown(PATHS, Gap::whole(Reason::OtherTree));
        }
        Ok(())
    }
}
