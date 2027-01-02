//! Report the outcome of each declared page state separately.
use super::{Answers, Crossing, MeasureId, Unit, UnitName, View, tool_reports, trends};
use crate::adapters::PageResult;
use crate::engine::answer::{BaseMatch, BaseValue, Finding, Reason, Rests, Sides, Value};
use std::collections::BTreeMap;
const SIZE: MeasureId = MeasureId("target-size");
const AXE: MeasureId = MeasureId("new-accessibility-findings");
const KEYS: MeasureId = MeasureId("keyboard-tasks");
const KLM: MeasureId = MeasureId("keystroke-model");
const VITALS: MeasureId = MeasureId("web-vitals");
const LIGHTHOUSE: MeasureId = MeasureId("lighthouse-score");
const ROWS: &[MeasureId] = &[
    SIZE,
    AXE,
    KEYS,
    KLM,
    VITALS,
    LIGHTHOUSE,
    MeasureId("visual-difference"),
    MeasureId("flashing"),
];
const NAME: UnitName = UnitName("browser");
pub(super) const UNIT: Browser = Browser;
#[derive(Debug)]
pub(super) struct Browser;
impl Unit for Browser {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        ROWS.contains(&row)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for &row in ROWS {
            out.answer_due(&[row], |answers| answer(view, answers, row));
        }
        Ok(())
    }
}
fn readings(row: MeasureId, result: PageResult) -> Result<Sides, Reason> {
    if row.0 != "flashing" {
        return Ok(tool_reports::series(result.now, result.earlier));
    }
    let count = |v| {
        tool_reports::whole_number(v)
            .map(Value::count)
            .ok_or(Reason::UnknownForm)
    };
    let bases = result
        .earlier
        .into_iter()
        .map(|v| count(v).map(BaseValue::same))
        .collect::<Result<_, _>>()?;
    Ok(Sides {
        head: count(result.now)?,
        bases,
    })
}
fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let mut pages = Vec::new();
    let mut names = Vec::new();
    for fact in tool_reports::observations(view, out, row, NAME.0)? {
        let (state, place) = tool_reports::named_place(fact)?;
        let results: Vec<PageResult> = serde_json::from_str(tool_reports::payload(view, fact)?)
            .map_err(|_error| Reason::UnknownForm)?;
        out.completed_test(row, state, BTreeMap::from([("readings", results.len())]));
        if row == VITALS && results.len() != 3 {
            out.unresolved_item(row, place.gap(Reason::NotRecorded));
        }
        for result in results {
            if result.earlier.len() != tool_reports::expected_bases(view) {
                return Err(Reason::NoBaseReport);
            }
            let name = format!("{state} / {}", result.label);
            pages.push((place.clone().named(&name), result));
            names.push(name);
        }
    }
    let history = if row == LIGHTHOUSE {
        trends::History::read(row, view, names.iter().map(String::as_str))?
    } else {
        trends::History::default()
    };
    for ((here, mut result), name) in pages.into_iter().zip(&names) {
        if matches!(row, AXE | KEYS) {
            if result.now > 0.0 && (row != AXE || result.earlier.iter().all(|v| *v == 0.0)) {
                let mut issue = Finding::new(here, result.note);
                issue.at_base = result
                    .earlier
                    .iter()
                    .map(|v| BaseMatch::from(*v > 0.0))
                    .collect();
                out.finding(row, issue);
            }
        } else {
            if row == KLM && result.label.ends_with(" (rare)") {
                out.informational(row, &here);
            }
            if row == VITALS {
                let edge = if name.ends_with(" LCP ms") {
                    2500.0
                } else if name.ends_with(" INP ms") {
                    200.0
                } else {
                    0.1
                };
                let flag = if result.now > edge {
                    Crossing::Beyond
                } else {
                    Crossing::Within
                };
                out.derived_result(row, &here, flag);
            }
            if row == LIGHTHOUSE {
                result.note =
                    "One Lighthouse load. Scores vary between runs. Check each audit separately."
                        .into();
                let upper = if name.ends_with(" performance") {
                    100.0
                } else {
                    f64::from(u32::MAX)
                };
                result
                    .note
                    .push_str(&history.with_spread(row, name, 0.0..=upper, result.now));
            }
            out.explain(row, &here, std::mem::take(&mut result.note));
            out.value(row, here, readings(row, result)?, Rests::OnPlace);
        }
    }
    Ok(())
}
