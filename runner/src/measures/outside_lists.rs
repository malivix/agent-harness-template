//! Compare the exact versions on each side against one dated publication history.
mod admission;
mod cards;
mod criticality;
mod provenance;
mod publications;
pub(crate) use admission::admission_items;
mod direct;
pub(crate) use direct::new_items;
pub(super) mod packages;
mod readings;
#[cfg(test)]
mod reports_tests;
#[cfg(test)]
mod tests;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Amount, BaseValue, Gap, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{ChangeStatus, SideSet};
use packages::Packages;
pub(crate) use packages::release_items;
use readings::Readings;
use std::collections::HashSet;
use std::sync::Arc;

pub(super) const UNIT: ReleaseRows = ReleaseRows;
const NAME: UnitName = UnitName("outside_lists");
const LAG: MeasureId = MeasureId("technical-lag");

#[derive(Clone, Copy, Debug)]
pub(super) struct ReleaseRows;

type Read = fn(&View<'_>, &mut Answers<'_>) -> Result<(), Reason>;

impl Unit for ReleaseRows {
    fn name(&self) -> UnitName {
        NAME
    }
    fn builds(&self, row: MeasureId) -> bool {
        row == publications::SEVERITY
            || row == publications::PROBABILITY
            || row == provenance::ROW
            || row == cards::ROW
            || row == criticality::ROW
            || row == admission::ROW
            || row == LAG
            || row == direct::ROW
            || row == direct::words::ROW
    }
    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[LAG], |out| {
            // A missing base limits comparison only. Keep that fact on the
            // shared view, but charge the scan to this row's own work.
            let bases = view.base_formats().unwrap_or_default();
            view.remaining(|local| lag(local, out, bases))
        });
        for (row, read) in [
            (direct::ROW, direct::answer as Read),
            (direct::words::ROW, direct::words::answer),
            (admission::ROW, admission::answer),
            (provenance::ROW, provenance::answer),
            (publications::SEVERITY, publications::severity),
            (publications::PROBABILITY, publications::probability),
            (cards::ROW, cards::answer),
            (criticality::ROW, criticality::answer),
        ] {
            out.answer_due(&[row], |out| view.remaining(|local| read(local, out)));
        }
        Ok(())
    }
}

type Revisions<'a> = (&'a str, &'a [String], &'a str);

/// A single report must account for the requested item and the current revisions.
fn report<T>(
    view: &View<'_>,
    evidence: &crate::adapters::Evidence,
    row: MeasureId,
    item: &str,
    parse: impl Fn(&crate::adapters::EvidenceFact, Option<Revisions<'_>>) -> Result<T, Reason>,
) -> Result<T, Reason> {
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
        &[item.into()],
        Reason::ItemLeftOut,
        |_, fact| parse(fact, live),
    )?;
    records.remove(item).ok_or(Reason::ItemLeftOut)?
}

fn days(number: f64) -> Value {
    Value::exact(Amount::Number(number))
}

fn lag(
    view: &View<'_>,
    out: &mut Answers<'_>,
    bases: &[crate::formats::Formats],
) -> Result<(), Reason> {
    out.looked(LAG, 0);
    let formats = view.formats()?;
    let items = release_items(formats, bases);
    let history = Readings::from(view.evidence(NAME.0)?, LAG, &items)?;
    let head = Packages::read(view, out, LAG, SideSet::HEAD, formats)?;
    let mut previous = Vec::new();
    for (i, base) in bases.iter().enumerate() {
        previous.push(Packages::read(view, out, LAG, SideSet::base(i), base)?);
    }
    let moved = moved(view)?;
    let mut maximum: Option<f64> = None;
    let mut complete = true;
    for (package, versions) in &head.0 {
        let path = &package.0;
        for key in versions {
            view.work().draw(1)?;
            let place = Place {
                path: Some(Arc::clone(path)),
                ..Place::project()
            }
            .named(key);
            let record = match history.get(key) {
                Ok(record) => record,
                Err(_omitted) => {
                    // The missing identity is reported once below, even when shared between sides.
                    complete = false;
                    continue;
                }
            };
            maximum = Some(maximum.map_or(record.value, |max| max.max(record.value)));
            let mut before = Vec::new();
            for base in &previous {
                view.work().draw(1)?;
                let prior = if moved.contains(path) {
                    BaseValue::Unknown(Reason::UnclearLink)
                } else {
                    base.previous(package, key, versions.len(), &history)
                };
                before.push(prior);
            }
            if !before.is_empty() && before.iter().all(|v| matches!(v, BaseValue::Absent)) {
                out.informational(LAG, &place);
            }
            out.looked(LAG, 1);
            out.explain(LAG, &place, record.description());
            out.value(
                LAG,
                place,
                Sides {
                    head: days(record.value),
                    bases: before,
                },
                Rests::OnPlace,
            );
        }
    }
    if complete && let Some(max) = maximum {
        show_maximum(out, max, &previous, &history);
    }
    for omitted in view.evidence(NAME.0)?.left_out_of(LAG.0) {
        out.unresolved_item(
            LAG,
            Gap::file(
                &Arc::from(std::path::Path::new(&omitted.item)),
                omitted.reason(),
            ),
        );
    }
    Ok(())
}

fn show_maximum(out: &mut Answers<'_>, max: f64, previous: &[Packages], history: &Readings<'_>) {
    let place = Place::project().named("maximum lag in days");
    out.informational(LAG, &place);
    out.value(
        LAG,
        place,
        Sides {
            head: days(max),
            bases: previous.iter().map(|base| base.maximum(history)).collect(),
        },
        Rests::OnScope,
    );
}

fn moved<'a>(view: &View<'a>) -> Result<HashSet<&'a Arc<std::path::Path>>, Reason> {
    let changes = view.change()?;
    Ok(changes
        .files
        .iter()
        .filter(|f| f.status == ChangeStatus::Renamed)
        .map(|f| &f.path)
        .collect())
}
