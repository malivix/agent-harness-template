//! Report the outcome of each declared page state separately.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::adapters::PageResult;
use crate::engine::answer::{BaseMatch, BaseValue, Finding, Reason, Rests, Sides, Value};
use std::collections::BTreeMap;
const SIZE: MeasureId = MeasureId("target-size");
const AXE: MeasureId = MeasureId("new-accessibility-findings");
const KEYS: MeasureId = MeasureId("keyboard-tasks");
const KLM: MeasureId = MeasureId("keystroke-model");
const ROWS: &[MeasureId] = &[
    SIZE,
    AXE,
    KEYS,
    KLM,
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
    for fact in tool_reports::observations(view, out, row, NAME.0)? {
        let (state, place) = tool_reports::named_place(fact)?;
        let results: Vec<PageResult> = serde_json::from_str(tool_reports::payload(view, fact)?)
            .map_err(|_error| Reason::UnknownForm)?;
        out.completed_test(row, state, BTreeMap::from([("readings", results.len())]));
        for result in results {
            if result.earlier.len() != tool_reports::expected_bases(view) {
                return Err(Reason::NoBaseReport);
            }
            let here = place.clone().named(&format!("{state} / {}", result.label));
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
                out.explain(row, &here, result.note.clone());
                out.value(row, here, readings(row, result)?, Rests::OnPlace);
            }
        }
    }
    Ok(())
}
