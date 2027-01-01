//! Values from isolated service experiments.
use super::{Answers, Crossing, MeasureId, Unit, UnitName, View, tool_reports};
use crate::adapters::ServiceStatistic;
use crate::engine::answer::{Amount, BaseMatch, Place, Reason, Rests, Sides, Value};
use std::fmt::Write as _;

const NAME: UnitName = UnitName("service_rig");
mod dependencies;
mod erasure;
mod overload;
mod register;
mod replies;
mod spans;
mod totals;
const LATENCY: MeasureId = MeasureId("latency-percentile");
const RATE: MeasureId = MeasureId("throughput");
const FLOW: MeasureId = MeasureId("littles-law-check");
const LOAD: &[MeasureId] = &[LATENCY, RATE, FLOW];
pub(super) const UNIT: Service = Service;
#[derive(Debug)]
pub(super) struct Service;

type Handler = fn(&View<'_>, &mut Answers<'_>, MeasureId) -> Result<(), Reason>;

const GROUPS: &[(&[MeasureId], Handler)] = &[
    (dependencies::ROWS, dependencies::answer),
    (overload::ROWS, overload::answer),
    (LOAD, answer),
    (replies::ROWS, replies::answer),
    (spans::ROWS, spans::answer),
];

impl Unit for Service {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == erasure::ROW
            || row == totals::ROW
            || row == register::ROW
            || GROUPS.iter().any(|(ids, _)| ids.contains(&row))
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[erasure::ROW], |rows| erasure::answer(view, rows));
        out.answer_due(&[register::ROW], |rows| register::answer(view, rows));
        out.answer_due(&[totals::ROW], |rows| totals::answer(view, rows));
        for &(ids, handle) in GROUPS {
            for &row in ids {
                out.answer_due(&[row], |rows| handle(view, rows, row));
            }
        }
        Ok(())
    }
}

fn decode<T: serde::de::DeserializeOwned>(
    view: &View<'_>,
    fact: &crate::adapters::EvidenceFact,
) -> Result<T, Reason> {
    serde_json::from_str(tool_reports::payload(view, fact)?).map_err(|_error| Reason::UnknownForm)
}

fn previous(place: &Place, observed: Vec<Option<bool>>) -> Vec<BaseMatch> {
    observed
        .into_iter()
        .map(|old| {
            old.map_or_else(
                || BaseMatch::NotKnown(place.gap(Reason::NoBaseReport)),
                BaseMatch::from,
            )
        })
        .collect()
}

fn compare(
    row: MeasureId,
    value: f64,
    s: &ServiceStatistic,
    note: &mut String,
) -> Result<Crossing, std::fmt::Error> {
    let rate = row == RATE;
    if let Some(limit) = s.target {
        let missed = if rate {
            value < f64::from(limit)
        } else {
            value > f64::from(limit)
        };
        let kind = if rate { "minimum" } else { "maximum" };
        let status = if missed { "missed" } else { "met" };
        write!(note, " The {kind} of {limit} was {status}.")?;
        return Ok(if missed {
            Crossing::Beyond
        } else {
            Crossing::Within
        });
    }
    if s.paired.is_empty() {
        note.push_str(" No limit or supported paired comparison.");
        return Ok(Crossing::NotComparable);
    }
    let mut beyond = true;
    let mut within = true;
    for &[a, b] in &s.paired {
        write!(note, " Paired change from base {a} to {b}.")?;
        beyond &= if rate { b < 0.0 } else { a > 0.0 };
        within &= if rate { a >= 0.0 } else { b <= 0.0 };
    }
    Ok(if beyond {
        Crossing::Beyond
    } else if within {
        Crossing::Within
    } else {
        Crossing::NotComparable
    })
}

fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, row, NAME.0)? else {
        return Ok(());
    };
    for fact in report.facts_of(row.0) {
        let s: ServiceStatistic = decode(view, fact)?;
        let place = tool_reports::place_of(fact);
        let mut note = format!(
            "{} requests per run over {} us. Runs {}. Seed {}.",
            s.samples, s.window_us, s.runs, s.seed
        );
        if let Some([a, b]) = s.range {
            write!(note, " Rank interval {a} to {b}.").map_err(|_error| Reason::TooLarge)?;
        }
        if row == FLOW {
            if !(0.9..=1.1).contains(&fact.value) {
                note.push_str(" The counters disagree. Latency and throughput are unknown.");
            }
        } else {
            let result =
                compare(row, fact.value, &s, &mut note).map_err(|_error| Reason::TooLarge)?;
            out.declared_result(row, &place, result);
        }
        out.explain(row, &place, note);
        out.value(
            row,
            place,
            Sides::head(Value::exact(Amount::Number(fact.value))),
            Rests::OnPlace,
        );
    }
    Ok(())
}
