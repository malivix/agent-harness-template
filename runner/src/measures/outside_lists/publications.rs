//! Describe the numbers already supplied, keeping each scale separate.
use super::{
    Amount, Answers, BaseValue, MeasureId, NAME, Place, Reason, Rests, Sides, Value, View,
};
use crate::adapters::{Publication, PublishedReading};
pub(super) const SEVERITY: MeasureId = MeasureId("cvss");
pub(super) const PROBABILITY: MeasureId = MeasureId("epss");

fn number(n: f64) -> Value {
    Value::exact(Amount::Number(n))
}
fn show(out: &mut Answers<'_>, report: Publication) {
    let today = &report.date;
    let current = &report.sets[0];
    let earlier = &report.sets[1..];
    for entry in report.entries {
        match entry {
            PublishedReading::Severity {
                record,
                kind,
                version,
                vector,
                score,
            } => {
                let place = Place::project().named(&format!("{record} {version} {kind}"));
                let text = format!(
                    "Published {today}, CVSS {version} {kind} score {score:.1}, {vector}. Comparison uses the highest score on this scale."
                );
                let key = (version, kind);
                let bases = earlier
                    .iter()
                    .map(|base| {
                        base.highest
                            .get(&key)
                            .map_or(BaseValue::Absent, |&n| BaseValue::same(number(n)))
                    })
                    .collect();
                if current.highest.get(&key).is_none_or(|&high| score < high)
                    || earlier.iter().any(|base| !base.highest.contains_key(&key))
                {
                    out.informational(SEVERITY, &place);
                }
                out.explain(SEVERITY, &place, text);
                out.value(
                    SEVERITY,
                    place,
                    Sides {
                        head: number(score),
                        bases,
                    },
                    Rests::OnPlace,
                );
            }
            PublishedReading::Probability {
                record,
                model,
                probability,
                percentile,
            } => {
                let place = Place::project().named(&record.to_string());
                let text = format!(
                    "Published {today}, EPSS {model} probability {probability}, percentile rank {percentile}."
                );
                if earlier.iter().any(|base| base.records.contains(&record)) {
                    out.informational(PROBABILITY, &place);
                }
                out.explain(PROBABILITY, &place, text);
                out.value(
                    PROBABILITY,
                    place,
                    Sides {
                        head: number(probability),
                        bases: Vec::new(),
                    },
                    Rests::OnPlace,
                );
            }
        }
    }
}
fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Result<(), Reason> {
    out.looked(row, 0);
    let evidence = view.evidence(NAME.0)?;
    let today = crate::clock::utc_time(crate::clock::now());
    let live = if evidence.tree.is_empty() {
        None
    } else {
        let change = view.change()?;
        let bases = change.bases.as_deref().map_err(|why| *why)?;
        Some((
            change.head.as_deref().ok_or(Reason::OtherTree)?,
            bases,
            &today[..10],
        ))
    };
    let mut records = crate::measures::package_records::read(
        evidence,
        row,
        &["publication".into()],
        Reason::ItemLeftOut,
        |_, fact| {
            view.work()
                .draw(1 + fact.text.as_ref().map_or(0, |t| t.len() as u64))?;
            Publication::read(fact, row.0, live)
        },
    )?;
    let publication = records.remove("publication").ok_or(Reason::ItemLeftOut)??;
    if publication.entries.is_empty() {
        return Err(Reason::TooFewValues);
    }
    out.looked(row, publication.entries.len() as u64);
    show(out, publication);
    Ok(())
}
pub(super) fn severity(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    answer(view, out, SEVERITY)
}
pub(super) fn probability(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    answer(view, out, PROBABILITY)
}
