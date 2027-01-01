//! Interpret functional model results from the report step.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{Amount, Place, Reason, Rests, Sides, Value};
use std::collections::BTreeMap;

const NAME: UnitName = UnitName("formal");
const STATES: MeasureId = MeasureId("model-states-explored");
const DEAD: MeasureId = MeasureId("dead-model-actions");
const QUERIES: MeasureId = MeasureId("solver-timeout-share");
const REPEATS: MeasureId = MeasureId("proof-stability");
pub(super) const UNIT: Formal = Formal;

#[derive(Debug)]
pub(super) struct Formal;
impl Unit for Formal {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        matches!(row, STATES | DEAD | QUERIES | REPEATS)
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[STATES], |out| states(view, out));
        tool_reports::findings(view, out, DEAD, NAME.0);
        tool_reports::shares(view, out, QUERIES, NAME.0, "unanswered");
        tool_reports::shares(view, out, REPEATS, NAME.0, "passed");
        Ok(())
    }
}

fn states(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::evidence(view, out, STATES, NAME.0) else {
        return Ok(());
    };
    view.work().draw(report.facts.len() as u64)?;
    let mut groups = BTreeMap::new();
    for fact in report.facts_of(STATES.0) {
        let unit = fact.unit.as_deref().ok_or(Reason::UnknownForm)?;
        let slot = match unit {
            "generated" => 0,
            "distinct" => 1,
            "queue" => 2,
            _ => return Err(Reason::UnknownForm),
        };
        let name = fact
            .name
            .as_deref()
            .and_then(|n| n.strip_suffix(unit))
            .ok_or(Reason::UnknownForm)?;
        let count = tool_reports::whole_number(fact.value).ok_or(Reason::UnknownForm)?;
        let (item, values) = groups.entry(name).or_insert((&fact.item, [None; 3]));
        if *item != &fact.item || values[slot].replace(count).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    for (model, (_, values)) in groups {
        let [Some(g), Some(d), Some(q)] = values else {
            return Err(Reason::ReportCut);
        };
        if d == 0 || g < d || q > d {
            return Err(Reason::UnknownForm);
        }
        for (key, n) in [("generated", g), ("distinct", d), ("queue", q)] {
            let place = Place::project().named(&format!("{model}{key}"));
            if key != "queue" {
                out.informational(STATES, &place);
            }
            out.value(STATES, place, Sides::head(Value::count(n)), Rests::OnPlace);
        }
        let number = |value| Amount::Count(value).as_number().ok_or(Reason::TooLarge);
        let estimate = number(d)? * number(g - d)? / 18_446_744_073_709_551_616.0;
        let place = Place::project().named(&format!("{model}estimate"));
        out.explain(
            STATES,
            &place,
            format!("Estimated chance of missing a state, {estimate:.9e}"),
        );
        out.value(
            STATES,
            place,
            Sides::head(Value::exact(Amount::Number(estimate))),
            Rests::OnPlace,
        );
    }
    Ok(())
}
