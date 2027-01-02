//! Report two sample distances separately and compare stability with a matched simulation.
use super::{
    Amount, Answers, BTreeMap, BaseValue, MeasureId, NAME, Reason, Rests, Sides, Value, View,
    tool_reports,
};
use crate::measures::{Crossing, trends};

#[cfg(test)]
mod tests;

pub(super) const INDEX: MeasureId = MeasureId("population-stability-index");
const DISTANCE: MeasureId = MeasureId("distribution-distance");
pub(super) const ROWS: &[MeasureId] = &[DISTANCE, INDEX];

type Simulation = (usize, u32, u32, u32, f64);
type Payload = (u32, u32, Vec<f64>, Option<Simulation>);

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let facts = tool_reports::observations(view, out, row, NAME.0)?.collect::<Vec<_>>();
    let history = if row == DISTANCE {
        trends::History::read(
            row,
            view,
            facts.iter().filter_map(|fact| fact.name.as_deref()),
        )?
    } else {
        trends::History::default()
    };
    for fact in facts {
        let (name, place) = tool_reports::named_place(fact)?;
        let (n, m, old, simulation): Payload =
            serde_json::from_str(tool_reports::payload(view, fact)?)
                .map_err(|_error| Reason::UnknownForm)?;
        if old.len() != tool_reports::expected_bases(view) || n.min(m) == 0 {
            return Err(Reason::ReportCut);
        }
        let mut counts = BTreeMap::from([("reference", n as usize), ("current", m as usize)]);
        let detail = if row == INDEX {
            let (bins, seed, draws, percentile, limit) = simulation.ok_or(Reason::NotRecorded)?;
            counts.extend([
                ("bins", bins),
                ("seed", seed as usize),
                ("draws", draws as usize),
                ("percentile", percentile as usize),
            ]);
            let crossing = if fact.value > limit {
                Crossing::Beyond
            } else {
                Crossing::Within
            };
            out.simulated_result(row, &place, crossing);
            format!(
                "Stability index over {bins} bins. Simulated percentile {percentile} was {limit:.6} from {draws} draws with seed {seed}."
            )
        } else {
            let unit = fact.unit.as_deref().ok_or(Reason::UnknownForm)?;
            let (description, max) = if name.ends_with(" / KS") {
                ("Largest gap between cumulative shares.".to_owned(), 1.0)
            } else {
                (
                    format!("Mean transport distance in {unit}."),
                    9_223_372_037.0,
                )
            };
            let change = history.with_spread(row, name, 0.0..=max, fact.value);
            format!("{description}{change}")
        };
        out.completed_test(row, name, counts);
        out.explain(
            row,
            &place,
            format!("Reference size {n}, current size {m}. {detail}"),
        );
        let exact = |x| Value::exact(Amount::Number(x));
        out.value(
            row,
            place,
            Sides {
                head: exact(fact.value),
                bases: old.into_iter().map(|x| BaseValue::same(exact(x))).collect(),
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}
