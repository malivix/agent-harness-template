//! Match each changed function against a complete recording.
use super::changed::change_of;
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{Amount, Finding, Gap, LineRange, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{FunctionFlags, PathClass};
use std::collections::BTreeMap;

pub(super) const UNIT: CountedCopy = CountedCopy;
const NAME: &str = "counted_copy";
const BOUNDARY: MeasureId = MeasureId("boundary-coverage");
const LOOPS: MeasureId = MeasureId("loop-coverage");
const DATA: MeasureId = MeasureId("data-flow-coverage");
const LINEAR: MeasureId = MeasureId("lcsaj-coverage");
const PRIME: MeasureId = MeasureId("prime-path-coverage");
const BASIS: MeasureId = MeasureId("basis-path-coverage");
const PATHS: MeasureId = MeasureId("path-coverage");

#[derive(Debug)]
pub(super) struct CountedCopy;
impl Unit for CountedCopy {
    fn name(&self) -> UnitName {
        UnitName(NAME)
    }
    fn builds(&self, row: MeasureId) -> bool {
        matches!(
            row,
            PATHS | BASIS | PRIME | LINEAR | DATA | LOOPS | BOUNDARY
        )
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for row in [PATHS, BASIS, PRIME, LINEAR, DATA, LOOPS, BOUNDARY] {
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
    if matches!(row, PATHS | LOOPS | BOUNDARY) && evidence.left_out_of(row.0).next().is_some() {
        return Ok(());
    }
    let mut seen = BTreeMap::new();
    let done: std::collections::BTreeSet<_> =
        evidence.done.get(row.0).into_iter().flatten().collect();
    for fact in evidence.facts_of(row.0).filter(|f| done.contains(&f.item)) {
        let (Some(path), Some(line), Some(name)) = (&fact.path, fact.line, &fact.name) else {
            return Err(Reason::UnknownForm);
        };
        let group = seen
            .entry((path.as_str(), line, name.as_str()))
            .or_insert_with(|| Group {
                item: &fact.item,
                values: BTreeMap::new(),
            });
        let key = fact.unit.as_deref().unwrap_or_default();
        if group.item != fact.item || group.values.insert(key, fact).is_some() {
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
            let span = if matches!(row, LOOPS | BOUNDARY) {
                function.lines
            } else {
                LineRange::one(line)
            };
            let place = Place::lines(&file.path, span).named(name);
            let Some(group) = seen.remove(&(path, line, name)) else {
                if row == LOOPS && function.counts.loops == 0 {
                    continue;
                }
                out.unknown(row, place.gap(Reason::NotReported));
                continue;
            };
            // A deletion in the old file need not touch a line in the new
            // one. Never attribute a missing route on that evidence alone.
            if !change.touches(function.lines) && (row != PATHS || group.count("")? != 0) {
                out.unknown(row, place.gap(Reason::UnclearLink));
                continue;
            }
            if row == BOUNDARY {
                group.boundaries(change, &place, out)?;
            } else if row == LOOPS {
                group.loops(change, &place, function.counts.loops, out)?;
            } else {
                group.answer(row, out, place)?;
            }
        }
    }
    if !seen.is_empty() {
        out.unknown(row, Gap::whole(Reason::OtherTree));
    }
    Ok(())
}

struct Group<'a> {
    item: &'a str,
    values: BTreeMap<&'a str, &'a crate::adapters::EvidenceFact>,
}

impl Group<'_> {
    fn count(&self, unit: &str) -> Result<u64, Reason> {
        self.values
            .get(unit)
            .and_then(|f| tool_reports::whole_number(f.value))
            .ok_or(Reason::UnknownForm)
    }
    fn share(&self, part: &str, whole: &str) -> Result<Sides, Reason> {
        let amount = Amount::Share {
            part: self.count(part)?,
            whole: self.count(whole)?,
        };
        if !amount.is_defined() {
            return Err(Reason::Undefined);
        }
        Ok(Sides::head(Value::exact(amount)))
    }
    fn boundaries(
        &self,
        change: &crate::engine::facts::ChangedFile,
        place: &Place,
        out: &mut Answers<'_>,
    ) -> Result<(), Reason> {
        let bounds = place.lines.ok_or(Reason::UnknownForm)?;
        for &unit in self.values.keys() {
            let line = unit.parse::<u32>().map_err(|_error| Reason::UnknownForm)?;
            let seen = self.count(unit)?;
            if seen > 7 || !(bounds.first..=bounds.last).contains(&line) {
                return Err(Reason::UnknownForm);
            }
            let mut site = place.clone();
            let lines = LineRange::one(line);
            site.lines = Some(lines);
            if !change.touches(lines) {
                if !change.removed.is_empty() {
                    out.unknown(BOUNDARY, site.gap(Reason::UnclearLink));
                }
            } else if seen & 2 == 0 {
                let neighbors = match seen {
                    1 => "Only the value just below ran.",
                    4 => "Only the value just above ran.",
                    5 => "Both neighboring values ran.",
                    _ => "Neither neighboring value ran.",
                };
                let mut hit = Finding::new(
                    site,
                    format!("No test used the exact boundary. {neighbors}"),
                );
                hit.sides = Sides::head(Value::count(1));
                out.finding(BOUNDARY, hit);
            }
        }
        Ok(())
    }
    fn loops(
        &self,
        change: &crate::engine::facts::ChangedFile,
        place: &Place,
        expected: u16,
        out: &mut Answers<'_>,
    ) -> Result<(), Reason> {
        let count = self.count("loops")?;
        if count != u64::from(expected) || count + 1 != self.values.len() as u64 {
            return Err(Reason::UnclearLink);
        }
        let bounds = place.lines.ok_or(Reason::UnknownForm)?;
        for &unit in self.values.keys().filter(|&&key| key != "loops") {
            let (start, end) = unit.split_once('-').ok_or(Reason::UnknownForm)?;
            let line = |s: &str| s.parse::<u32>().map_err(|_error| Reason::UnknownForm);
            let lines = LineRange {
                first: line(start)?,
                last: line(end)?,
            };
            if lines.first < bounds.first || lines.last > bounds.last || lines.first > lines.last {
                return Err(Reason::UnknownForm);
            }
            let mut site = place.clone();
            site.lines = Some(LineRange::one(lines.first));
            let seen = self.count(unit)?;
            if seen > 7 {
                return Err(Reason::UnknownForm);
            }
            if !change.touches(lines) {
                if !change.removed.is_empty() {
                    out.unknown(LOOPS, site.gap(Reason::UnclearLink));
                }
                continue;
            }
            let mut missing = Vec::new();
            if seen & 1 == 0 {
                missing.push("zero");
            }
            if seen & 4 == 0 {
                missing.push("two or more");
            }
            if !missing.is_empty() {
                let text = format!(
                    "No test recorded {} passes through this loop.",
                    missing.join(" or ")
                );
                let mut finding = Finding::new(site, text);
                finding.sides = Sides::head(Value::count(missing.len() as u64));
                out.finding(LOOPS, finding);
            }
        }
        Ok(())
    }
    fn answer(&self, row: MeasureId, out: &mut Answers<'_>, place: Place) -> Result<(), Reason> {
        match row {
            DATA if self.values.len() == 6 => {
                let name = place.name.as_deref().ok_or(Reason::UnknownForm)?;
                let results = [
                    ("definitions", self.share("writes", "all-writes")?),
                    ("definition-use pairs", self.share("pairs", "all-pairs")?),
                    ("routes to reads", self.share("routes", "all-routes")?),
                ];
                for (title, value) in results {
                    out.value(
                        row,
                        place.clone().named(&format!("{name} {title}")),
                        value,
                        Rests::OnPlace,
                    );
                }
            }
            PRIME if self.values.len() == 4 => {
                let name = place.name.as_deref().ok_or(Reason::UnknownForm)?;
                let paths = self.share("prime", "paths")?;
                let pairs = self.share("pairs", "possible")?;
                out.value(
                    row,
                    place.clone().named(&format!("{name} prime paths")),
                    paths,
                    Rests::OnPlace,
                );
                out.value(
                    row,
                    place.clone().named(&format!("{name} edge pairs")),
                    pairs,
                    Rests::OnPlace,
                );
            }
            LINEAR if self.values.len() == 2 => {
                out.value(row, place, self.share("taken", "all")?, Rests::OnPlace);
            }
            BASIS if self.values.len() == 2 && self.count("rank")? > 0 => {
                out.value(row, place, self.share("rank", "all")?, Rests::OnPlace);
            }
            PATHS if self.values.len() == 1 => {
                let missing = self.count("")?;
                if missing > 0 {
                    let text = self.values[""].text.clone().ok_or(Reason::UnknownForm)?;
                    let mut finding = Finding::new(place, text);
                    finding.sides = Sides::head(Value::count(missing));
                    out.finding(PATHS, finding);
                }
            }
            _ => return Err(Reason::UnknownForm),
        }
        Ok(())
    }
}
