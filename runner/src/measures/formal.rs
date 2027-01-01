//! Interpret functional model results from the report step.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{Amount, Place, Reason, Rests, Sides, Value};
use std::collections::BTreeMap;

const NAME: UnitName = UnitName("formal");
const STATES: MeasureId = MeasureId("model-states-explored");
const DEAD: MeasureId = MeasureId("dead-model-actions");
const QUERIES: MeasureId = MeasureId("solver-timeout-share");
const REPEATS: MeasureId = MeasureId("proof-stability");
const SYMBOLIC: MeasureId = MeasureId("symbolic-paths-closed");
const BOUNDED: MeasureId = MeasureId("bounded-proof");
const SPEC: MeasureId = MeasureId("spec-mutant-coverage");
const CONTRACT: MeasureId = MeasureId("contract-weakened");
const VACUOUS: MeasureId = MeasureId("vacuous-passes");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::answer::Outcome;
    use crate::measures::Catalog;
    use crate::parsers::facts::{Beside, Case};

    #[test]
    fn completed_head_cannot_clear_an_incomplete_base_loop() {
        let report = serde_json::json!({
            "format":1,"request":"study","request_hash":"","adapter":"formal",
            "tool":"kani","tool_version":"0.69.0","tree":"",
            "done":{"bounded-proof":["loop"]},"more_items":{},"left_out":[],
            "facts":[
                {"row":"bounded-proof","item":"loop","name":"sum","path":"sum.rs",
                 "line":5,"unit":"completed","value":7},
                {"row":"bounded-proof","item":"loop","name":"sum","path":"sum.rs",
                 "line":5,"value":0}
            ],"probe_facts":{},"complete":true
        });
        let evidence = serde_json::from_value(report).unwrap();
        let catalog = Catalog::load().unwrap();
        let result = Case::default()
            .judge(
                catalog.find(BOUNDED.0).unwrap(),
                &UNIT,
                Beside {
                    evidence: Some(&evidence),
                    ..Beside::NOTHING
                },
            )
            .unwrap();
        assert_eq!(result.test_runs["sum"]["completed"], 7);
        assert!(
            matches!(result.outcome, Outcome::Unknown { .. }),
            "{result:?}"
        );
    }
}
pub(super) const UNIT: Formal = Formal;

#[derive(Debug)]
pub(super) struct Formal;
impl Unit for Formal {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        matches!(
            row,
            STATES | DEAD | QUERIES | REPEATS | SYMBOLIC | BOUNDED | VACUOUS | CONTRACT | SPEC
        )
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[STATES], |out| states(view, out));
        for id in [DEAD, SYMBOLIC, BOUNDED, VACUOUS, SPEC] {
            tool_reports::findings(view, out, id, NAME.0);
        }
        out.answer_due(&[CONTRACT], |out| contracts(view, out));
        out.answer_due(&[BOUNDED], |out| bounds(view, out));
        tool_reports::shares(view, out, QUERIES, NAME.0, "unanswered");
        tool_reports::shares(view, out, REPEATS, NAME.0, "passed");
        Ok(())
    }
}

fn contracts(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    if !super::names::announced_break(view)? {
        tool_reports::findings(view, out, CONTRACT, NAME.0);
    } else if let Some(report) = tool_reports::evidence(view, out, CONTRACT, NAME.0) {
        view.work().draw(report.facts.len() as u64)?;
        for fact in report.facts_of(CONTRACT.0).filter(|f| f.value > 0.0) {
            out.declared_break(CONTRACT, tool_reports::place_of(fact));
        }
    }
    Ok(())
}

fn bounds(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let report = view.evidence(NAME.0)?;
    view.work().draw(report.facts.len() as u64)?;
    let mut names = std::collections::BTreeSet::new();
    for fact in report.facts_of(BOUNDED.0) {
        let Some(unit) = fact.unit.as_deref() else {
            continue;
        };
        let key = match unit {
            "completed" => "completed",
            "incomplete" => "incomplete",
            "refuted" => "refuted",
            _ => return Err(Reason::UnknownForm),
        };
        let n = tool_reports::whole_number(fact.value)
            .and_then(|v| usize::try_from(v).ok())
            .ok_or(Reason::UnknownForm)?;
        let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        if !names.insert(name) {
            return Err(Reason::UnclearLink);
        }
        out.completed_test(BOUNDED, name, BTreeMap::from([(key, n)]));
        if key == "incomplete" || fact.base.is_none() {
            let path = fact.path.as_deref().ok_or(Reason::UnknownForm)?;
            out.unknown(BOUNDED, tool_reports::gap(path, Reason::IncompleteLoop));
        }
    }
    Ok(())
}

fn states(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, STATES, NAME.0)? else {
        return Ok(());
    };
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
