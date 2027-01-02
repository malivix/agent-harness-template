//! Compare counts for the same declared rules across complete snapshots.
use super::{Answers, MeasureId, Unit, UnitName, View, tool_reports};
use crate::engine::answer::{Amount, BaseMatch, BaseValue, Finding, Reason, Rests, Sides, Value};
use std::collections::BTreeMap;

mod calibration;
mod freshness;
mod privacy;
mod samples;
mod skew;
mod slices;

const NAME: UnitName = UnitName("data_rows");
const RULES: MeasureId = MeasureId("broken-data-rules");
const FILLED: MeasureId = MeasureId("iso-25012-data-quality");
const G3: MeasureId = MeasureId("functional-dependency-g3");
const SNAPSHOT: &[MeasureId] = &[RULES, FILLED, G3];

pub(super) const UNIT: Data = Data;
#[derive(Debug)]
pub(super) struct Data;
impl Unit for Data {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        SNAPSHOT.contains(&row)
            || row == calibration::ROW
            || row == privacy::ROW
            || row == slices::ROW
            || samples::ROWS.contains(&row)
            || row == freshness::ROW
            || row == skew::ROW
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for &row in SNAPSHOT {
            out.answer_due(&[row], |rows| answer(view, rows, row));
        }
        out.answer_due(&[freshness::ROW], |rows| freshness::answer(view, rows));
        out.answer_due(&[calibration::ROW], |rows| calibration::answer(view, rows));
        out.answer_due(&[privacy::ROW], |rows| privacy::answer(view, rows));
        out.answer_due(&[slices::ROW], |rows| slices::answer(view, rows));
        out.answer_due(&[skew::ROW], |rows| skew::answer(view, rows));
        for &row in samples::ROWS {
            out.answer_due(&[row], |rows| samples::answer(view, rows, row));
        }
        Ok(())
    }
}

fn series(current: f64, old: Vec<f64>) -> Sides {
    let exact = |x| Value::exact(Amount::Number(x));
    Sides {
        head: exact(current),
        bases: old.into_iter().map(|x| BaseValue::same(exact(x))).collect(),
    }
}

type History = (Option<String>, Vec<Option<[u32; 2]>>);
fn ratio([part, total]: [u32; 2]) -> Value {
    Value::exact(Amount::Number(f64::from(part) / f64::from(total)))
}

fn previous(old: &[Option<[u32; 2]>]) -> Vec<BaseValue> {
    old.iter()
        .map(|prior| {
            prior.map_or(BaseValue::Unknown(Reason::NotRecorded), |pair| {
                BaseValue::same(ratio(pair))
            })
        })
        .collect()
}

fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    for fact in tool_reports::observations(view, out, row, NAME.0)? {
        let (name, place) = tool_reports::named_place(fact)?;
        let (column, counts): History = serde_json::from_str(tool_reports::payload(view, fact)?)
            .map_err(|_error| Reason::UnknownForm)?;
        if counts.len() != tool_reports::expected_bases(view) + 1 {
            return Err(Reason::NoBaseReport);
        }
        if counts
            .iter()
            .flatten()
            .any(|[n, d]| *d == 0 || n > d || (row == G3 && n == d))
        {
            return Err(Reason::ReportCut);
        }
        let Some([n, d]) = counts[0] else {
            out.unresolved_item(row, place.gap(Reason::NotRecorded));
            continue;
        };
        let old = &counts[1..];
        let (part, total) = match row {
            RULES => ("broken", "rows"),
            FILLED => ("filled", "required"),
            G3 => ("removals", "rows"),
            _ => return Err(Reason::NotBuilt),
        };
        out.completed_test(
            row,
            name,
            BTreeMap::from([(part, n as usize), (total, d as usize)]),
        );
        if row == RULES {
            if n > 0 {
                let field = column.ok_or(Reason::ReportCut)?;
                let mut finding = Finding::new(
                    place,
                    format!("{n} of {d} rows failed the rule for {field}."),
                );
                finding.at_base = old
                    .iter()
                    .map(|prior| {
                        prior
                            .map(|[bad, _]| BaseMatch::from(bad > 0))
                            .ok_or(Reason::NoBaseReport)
                    })
                    .collect::<Result<_, _>>()?;
                out.finding(row, finding);
            }
            continue;
        }
        let note = if row == FILLED {
            out.minimum(row, &place, 1.0);
            format!(
                "{n} of {d} required cells were filled. Other data quality characteristics were not assessed."
            )
        } else {
            let field = column.ok_or(Reason::ReportCut)?;
            format!(
                "At least {n} of {d} rows must be removed for each key to have one {field} value."
            )
        };
        out.explain(row, &place, note);
        out.value(
            row,
            place,
            Sides {
                head: ratio([n, d]),
                bases: previous(old),
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}
