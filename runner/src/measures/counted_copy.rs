//! Match each changed function against a complete recording.
mod comparisons;
mod decisions;
mod fallback;
mod growth;
mod states;

use super::changed::change_of;
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{Amount, Finding, Gap, LineRange, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{FunctionFlags, PathClass};
use std::collections::BTreeMap;

pub(super) const UNIT: CountedCopy = CountedCopy;
const NAME: &str = "counted_copy";
const GROWTH: MeasureId = MeasureId("property-test-growth");
const FALLBACK: MeasureId = MeasureId("fallback-looks-like-answer");
const STATES: MeasureId = MeasureId("state-transition-coverage");
const CONDITION: MeasureId = MeasureId("condition-coverage");
const UNIQUE: MeasureId = MeasureId("mcdc-unique-cause");
const MASKING: MeasureId = MeasureId("mcdc-masking");
const LEDGER: MeasureId = MeasureId("open-path-ledger");
const INPUTS: MeasureId = MeasureId("input-partition-coverage");
const CELLS: MeasureId = MeasureId("cell-table");
const DISTANCE: MeasureId = MeasureId("branch-distance");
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
            PATHS
                | BASIS
                | PRIME
                | LINEAR
                | DATA
                | LOOPS
                | BOUNDARY
                | CELLS
                | DISTANCE
                | INPUTS
                | LEDGER
                | CONDITION
                | UNIQUE
                | MASKING
                | STATES
                | FALLBACK
                | GROWTH
        )
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for row in [
            PATHS, BASIS, PRIME, LINEAR, DATA, LOOPS, BOUNDARY, CELLS, DISTANCE, INPUTS, LEDGER,
            CONDITION, UNIQUE, MASKING, STATES, FALLBACK, GROWTH,
        ] {
            if let Err(why) = report(view, out, row) {
                out.unknown(row, Gap::whole(why));
            }
        }
        Ok(())
    }
}

fn unavailable(out: &mut Answers<'_>, row: MeasureId, gap: Gap) {
    if matches!(row, UNIQUE | MASKING) {
        out.unresolved_item(row, gap);
    } else {
        out.unknown(row, gap);
    }
}

fn report(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    if row == FALLBACK && out.is_due(row) {
        return fallback::report(view, out);
    }
    let Some(evidence) = tool_reports::evidence(view, out, row, NAME) else {
        return Ok(());
    };
    if row == GROWTH {
        return growth::report(view, out, grouped(evidence, row)?);
    }
    if row == STATES {
        return states::report(view, out, grouped(evidence, row)?);
    }
    if matches!(
        row,
        PATHS | LEDGER | LOOPS | BOUNDARY | CELLS | DISTANCE | UNIQUE | MASKING
    ) && evidence.left_out_of(row.0).next().is_some()
    {
        return Ok(());
    }
    report_changed(view, out, row, grouped(evidence, row)?)
}

fn report_changed<'a>(
    view: &View<'a>,
    out: &mut Answers<'_>,
    row: MeasureId,
    mut seen: Observed<'a>,
) -> Result<(), Reason> {
    let mut distances = Vec::new();
    let head = view.head();
    for record in head.records() {
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if file.class != PathClass::Product {
            continue;
        }
        let change = change_of(view.sources(), &file.path);
        if change.is_none() && !matches!(row, CONDITION | UNIQUE | MASKING) {
            continue;
        }
        view.work().draw(1 + record.functions.len() as u64)?;
        let path = file.path.to_str().ok_or(Reason::Unreadable)?;
        for function in &record.functions {
            let line = function.lines.first;
            let name = head.name(function.name);
            let key = (path, line, name);
            let Some(change) = change else {
                seen.remove(&key);
                continue;
            };
            let flags = function.flags;
            if flags.has(FunctionFlags::TEST)
                || flags.has(FunctionFlags::NO_BODY)
                || (change.removed.is_empty() && !change.touches(function.lines))
            {
                if matches!(row, CONDITION | UNIQUE | MASKING) {
                    seen.remove(&key);
                }
                continue;
            }
            let span = if matches!(
                row,
                LOOPS | BOUNDARY | CELLS | DISTANCE | CONDITION | UNIQUE | MASKING
            ) {
                function.lines
            } else {
                LineRange::one(line)
            };
            let place = Place::lines(&file.path, span).named(name);
            let Some(group) = seen.remove(&key) else {
                if row == LOOPS && function.counts.loops == 0 {
                    continue;
                }
                unavailable(out, row, place.gap(Reason::NotReported));
                continue;
            };
            // A deletion in the old file need not touch a line in the new
            // one. Never attribute a missing route on that evidence alone.
            if !change.touches(function.lines) && (row != PATHS || group.count("")? != 0) {
                unavailable(out, row, place.gap(Reason::UnclearLink));
                continue;
            }
            if matches!(row, BOUNDARY | CELLS | DISTANCE) {
                distances.extend(group.comparisons(row, change, &place, out)?);
            } else if matches!(row, CONDITION | UNIQUE | MASKING) {
                group.decisions(row, view, place, out)?;
            } else if row == LEDGER {
                let prior = if change.status == crate::engine::facts::ChangeStatus::Added {
                    view.bases().map_or(0, <[crate::engine::Project]>::len)
                } else {
                    0
                };
                group.ledger(place, prior, out)?;
            } else if row == LOOPS {
                group.loops(change, &place, function.counts.loops, out)?;
            } else {
                group.answer(row, out, place)?;
            }
        }
    }
    distances.sort_by_key(|(steps, _)| *steps);
    for (_, hit) in distances {
        out.finding(DISTANCE, hit);
    }
    if !seen.is_empty() {
        out.unknown(row, Gap::whole(Reason::OtherTree));
    }
    Ok(())
}

type Observed<'a> = BTreeMap<(&'a str, u32, &'a str), Group<'a>>;

fn grouped(evidence: &crate::adapters::Evidence, row: MeasureId) -> Result<Observed<'_>, Reason> {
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
    Ok(seen)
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
    fn missed_paths(&self, place: Place) -> Result<Option<(Finding, u64)>, Reason> {
        let missing = self.count("")?;
        if missing == 0 {
            return Ok(None);
        }
        let text = self.values[""].text.clone().ok_or(Reason::UnknownForm)?;
        let mut finding = Finding::new(place, text);
        finding.sides = Sides::head(Value::count(missing));
        Ok(Some((finding, missing)))
    }
    fn ledger(&self, place: Place, prior: usize, out: &mut Answers<'_>) -> Result<(), Reason> {
        if let Some((mut finding, missing)) = self.missed_paths(place)? {
            finding.at_base = if prior == 0 {
                self.values[""]
                    .base
                    .and_then(tool_reports::whole_number)
                    .map(|before| crate::engine::answer::BaseMatch::from(missing <= before))
                    .into_iter()
                    .collect()
            } else if prior == 1 {
                vec![crate::engine::answer::BaseMatch::NotThere]
            } else {
                Vec::new()
            };
            out.finding(LEDGER, finding);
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
            INPUTS if self.values.len() == 2 => {
                let fraction = self.share("used", "blocks")?;
                if let Some(text) = &self.values["used"].text {
                    out.explain(row, &place, text.clone());
                }
                out.value(row, place, fraction, Rests::OnPlace);
            }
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
                if let Some((finding, _)) = self.missed_paths(place)? {
                    out.finding(PATHS, finding);
                }
            }
            _ => return Err(Reason::UnknownForm),
        }
        Ok(())
    }
}

#[test]
fn a_matching_prior_count_distinguishes_an_increase_from_a_repeat() {
    use crate::engine::Work;
    use crate::engine::answer::BaseMatch;
    use crate::engine::facts::FactSet;
    use crate::measures::Catalog;
    let catalog = Catalog::load().unwrap();
    for (before, added, expected) in [
        (Some(1), 0, vec![BaseMatch::NotThere]),
        (Some(2), 0, vec![BaseMatch::There]),
        (Some(3), 0, vec![BaseMatch::There]),
        (None, 0, vec![]),
        (None, 1, vec![BaseMatch::NotThere]),
        (None, 2, vec![]),
    ] {
        let fact=serde_json::from_value(serde_json::json!({"row":"open-path-ledger","value":2,"base":before,"text":"two missing routes","item":"case"})).unwrap();
        let group = Group {
            item: "case",
            values: [("", &fact)].into(),
        };
        let mut answers = Answers::new(&[catalog.find(LEDGER.0).unwrap()]);
        answers.looked(LEDGER, 1);
        group.ledger(Place::project(), added, &mut answers).unwrap();
        let reports = answers.finish(Ok(()), &Work::new(100, None, FactSet::ALL));
        assert_eq!(reports[0].answers.findings[0].at_base, expected);
    }
}
