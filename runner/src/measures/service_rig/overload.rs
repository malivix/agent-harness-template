//! Timely work and sustained recovery have separate comparisons.
use super::{Answers, Crossing, MeasureId, NAME, Reason, View, tool_reports};
use crate::adapters::Surge;
use crate::engine::answer::{Amount, BaseValue, Rests, Sides, Value};
use std::collections::BTreeMap;

const WORK: MeasureId = MeasureId("goodput-under-overload");
const USE: MeasureId = MeasureId("resource-saturation");
pub(super) const ROWS: &[MeasureId] = &[WORK, USE];

fn targets(view: &View<'_>, row: MeasureId) -> Result<BTreeMap<String, f64>, Reason> {
    if row != USE {
        return Ok(BTreeMap::new());
    }
    let Some(model) = view.optional_declarations()? else {
        return Ok(BTreeMap::new());
    };
    let limits = &model.limits;
    view.work().draw(limits.len() as u64)?;
    let mut targets = BTreeMap::new();
    for limit in limits.iter().filter(|l| l.row == USE.0) {
        if limit.unit != "percent" || !(0.0..=100.0).contains(&limit.value) {
            return Err(Reason::UnknownForm);
        }
        targets
            .entry(limit.place.clone())
            .and_modify(|v: &mut f64| *v = v.min(limit.value))
            .or_insert(limit.value);
    }
    Ok(targets)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, row, NAME.0)? else {
        return Ok(());
    };
    let targets = targets(view, row)?;
    let exact = |v| Value::exact(Amount::Number(v));
    let expected = tool_reports::expected_bases(view);
    for fact in report.facts_of(row.0) {
        let place = tool_reports::place_of(fact);
        let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        let mut sides = Sides::head(exact(fact.value));
        let note = match (row, super::decode(view, fact)?) {
            (
                WORK,
                Surge::Calls {
                    span,
                    deadline,
                    timely,
                    late,
                    failed,
                    restarts,
                    prior,
                },
            ) => {
                if prior.len() != expected {
                    return Err(Reason::NoBaseReport);
                }
                sides.bases = prior
                    .into_iter()
                    .map(|n| BaseValue::same(exact(f64::from(n))))
                    .collect();
                let extra = if name.ends_with(" recovered us") {
                    recovery(out, &place, span, fact.value, restarts)
                } else {
                    String::new()
                };
                format!(
                    "Four windows of {span} us at normal, double, normal and normal demand. Within {deadline} us {timely:?}. Late {late:?}. Invalid {failed:?}.{extra}"
                )
            }
            (
                USE,
                Surge::Pool {
                    span,
                    slots,
                    prior,
                    busy,
                    waiting,
                    peak,
                },
            ) => {
                let target = targets.get(name).or_else(|| targets.get("*"));
                let limit = target.copied().unwrap_or(70.0);
                let warn = fact.value > limit || (target.is_none() && peak > 0);
                let rule = if target.is_some() {
                    "declared limit"
                } else {
                    "display boundary, also flag any waiting"
                };
                out.declared_result(
                    USE,
                    &place,
                    if warn {
                        Crossing::Beyond
                    } else {
                        Crossing::Within
                    },
                );
                format!(
                    "Peak busy percent. {limit}% {rule}. Slots {slots}, previously {prior:?}. Each window is {span} us. Busy slot us {busy:?}. Waiting request us {waiting:?}. At most {peak} waiting."
                )
            }
            _ => return Err(Reason::UnknownForm),
        };
        out.explain(row, &place, note);
        out.value(row, place, sides, Rests::OnPlace);
    }
    Ok(())
}

fn recovery(
    out: &mut Answers<'_>,
    place: &crate::engine::answer::Place,
    span: u32,
    duration: f64,
    restarts: u32,
) -> String {
    out.completed_test(
        WORK,
        "recovery",
        BTreeMap::from([
            ("recovered", usize::from(duration > 0.0)),
            ("restarted", usize::from(restarts > 0)),
        ]),
    );
    if duration > 0.0 {
        let delay = f64::from(2 * span) - duration;
        return format!(" Normal service held from {delay} us after demand fell.");
    }
    out.minimum(WORK, place, 1.0);
    if restarts > 0 {
        " The service restarted.".into()
    } else {
        " Normal service did not return and hold.".into()
    }
}
