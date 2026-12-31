//! A check has its own series. No combined score or automatic threshold.
use super::{Amount, Answers, MeasureId, NAME, Place, Reason, Rests, Sides, Value, View};
use crate::adapters::CheckHistory;
use std::collections::BTreeMap;
#[cfg(test)]
mod tests;

pub(super) const ROW: MeasureId = MeasureId("scorecard");

fn trend(current: i32, prior: &[i32]) -> String {
    let Some(last) = prior.first() else {
        return String::new();
    };
    let change = current - last;
    if prior.len() == 20 {
        let mean = f64::from(prior.iter().sum::<i32>()) / 20.;
        format!(
            ", change {change:+}, mean of 20 earlier values {mean:.2}, difference {:+.2}",
            f64::from(current) - mean
        )
    } else {
        format!(", change {change:+}")
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let evidence = view.evidence(NAME.0)?;
    out.looked(ROW, 0);
    let today = crate::clock::utc_time(crate::clock::now());
    let mut reports = crate::measures::package_records::read(
        evidence,
        ROW,
        &["project".into()],
        Reason::ItemLeftOut,
        |_, fact| CheckHistory::read(fact, (!evidence.tree.is_empty()).then_some(&today[..10])),
    )?;
    let history = reports.remove("project").ok_or(Reason::ItemLeftOut)??;
    let latest = history.points().next().ok_or(Reason::NotReported)?;
    let mut series = BTreeMap::new();
    for (name, score) in latest.readings() {
        view.work().draw(1)?;
        series.insert(
            name,
            (
                if score < 0 {
                    Err(Reason::Undefined)
                } else {
                    Ok(score)
                },
                Vec::new(),
            ),
        );
    }
    for (index, point) in history.comparable().enumerate() {
        for (name, score) in point.readings() {
            view.work().draw(1)?;
            let (_, prior) = series
                .entry(name)
                .or_insert_with(|| (Err(Reason::ItemLeftOut), Vec::new()));
            if score >= 0 && prior.len() == index {
                prior.push(score);
            }
        }
    }
    for (name, (score, prior)) in series {
        let score = match score {
            Ok(n) => n,
            Err(reason) => {
                out.unresolved_item(ROW, crate::measures::tool_reports::gap(name, reason));
                continue;
            }
        };
        let place = Place::project().named(name);
        let change = trend(score, &prior);
        out.looked(ROW, 1);
        out.explain(
            ROW,
            &place,
            format!(
                "published {} for {} with {}, value {score}{change}",
                latest.observed,
                &latest.revision[..12],
                latest.version()
            ),
        );
        out.value(
            ROW,
            place,
            Sides {
                head: Value::exact(Amount::Number(f64::from(score))),
                bases: Vec::new(),
            },
            Rests::OnPlace,
        );
    }
    Ok(())
}
