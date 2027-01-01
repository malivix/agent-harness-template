//! Two matched workload sizes give a slope, not an asymptotic guarantee.
use super::{Answers, BTreeMap, MeasureId, NAME, Reason, View, tool_reports};
use crate::adapters::DriverCounts;
use crate::engine::answer::{Amount, BaseValue, Comparison, Direction, Rests, Sides, Value};
use crate::measures::Crossing;

pub(super) const ROW: MeasureId = MeasureId("calls-per-item");

fn rate(n: f64) -> Value {
    Value::exact(Amount::Number(n))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, ROW, NAME.0)? else {
        return Ok(());
    };
    let expected = view
        .sources()
        .change
        .bases
        .as_ref()
        .map_or(1, |b| b.len().max(1));
    for fact in report.facts_of(ROW.0) {
        let place = tool_reports::place_of(fact);
        let name = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        let unit = fact.unit.as_deref().ok_or(Reason::UnknownForm)?;
        let text = fact.text.as_deref().ok_or(Reason::ReportCut)?;
        view.work().draw(text.len() as u64)?;
        let data: DriverCounts =
            serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
        if data.previous.len() != expected {
            return Err(Reason::NoBaseReport);
        }
        let mut bases = Vec::new();
        for previous in &data.previous {
            bases.push(match previous {
                None => BaseValue::Absent,
                Some(old) => BaseValue::same(rate(data.slope(*old)?)),
            });
        }
        let sides = Sides {
            head: rate(data.slope(data.counts)?),
            bases,
        };
        if !data.batch && sides.compare(Direction::Above) == Comparison::NoBase {
            out.informational_by_default(ROW, &place);
        }
        let [a, b] = data.counts;
        let [small, large] = data.sizes;
        out.explain(
            ROW,
            &place,
            format!("{unit} per additional item. {a} calls for {small} items and {b} for {large}."),
        );
        out.completed_test(
            ROW,
            name,
            BTreeMap::from([
                ("small_size", small as usize),
                ("large_size", large as usize),
                ("small_calls", a as usize),
                ("large_calls", b as usize),
                ("extra_calls", b.saturating_sub(a) as usize),
                ("fewer_calls", a.saturating_sub(b) as usize),
            ]),
        );
        out.value(ROW, place, sides, Rests::OnPlace);
    }
    Ok(())
}

/// A new entry without a batch form is informational before this comparison.
pub(in crate::measures) fn crossing(sides: &Sides) -> Crossing {
    match sides.compare(Direction::Above) {
        Comparison::Worse => Crossing::Beyond,
        Comparison::NotComparable => Crossing::NotComparable,
        Comparison::NoBase if sides.bases.is_empty() => Crossing::NotComparable,
        Comparison::NoBase
            if sides
                .head
                .amount
                .as_number()
                .is_some_and(|slope| slope > 0.0) =>
        {
            Crossing::Beyond
        }
        Comparison::NotWorse | Comparison::NoBase => Crossing::Within,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn growth_must_hold_against_all_existing_bases() {
        let old = |n| BaseValue::same(rate(n));
        let check = |head, bases| {
            crossing(&Sides {
                head: rate(head),
                bases,
            })
        };
        assert_eq!(check(1.0, vec![old(0.5), old(0.75)]), Crossing::Beyond);
        assert_eq!(check(1.0, vec![old(0.5), old(1.0)]), Crossing::Within);
        assert_eq!(check(0.25, vec![BaseValue::Absent]), Crossing::Beyond);
        assert_eq!(check(0.0, vec![BaseValue::Absent]), Crossing::Within);
        assert_eq!(
            check(1.0, vec![BaseValue::Unknown(Reason::NoBaseReport)]),
            Crossing::NotComparable
        );
    }
}
