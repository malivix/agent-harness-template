//! A missing read must not undo a confirmed leftover in a different store.
use super::{Answers, MeasureId, NAME, Reason, View, tool_reports};
use crate::engine::answer::{Finding, Place};
use std::collections::BTreeMap;

pub(super) const ROW: MeasureId = MeasureId("erasure-completeness");
type Counts = (Option<u32>, Option<u32>, bool);

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let Some(report) = tool_reports::for_grouping(view, out, ROW, NAME.0)? else {
        return Ok(());
    };
    let stores = &view.declared()?.erasure_stores;
    if stores.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    if let Err(why) = &view.sources().change.bases {
        out.unresolved_item(ROW, Place::project().gap(*why));
    }
    view.work().draw(stores.len() as u64)?;
    let mut readings = BTreeMap::new();
    for fact in report.facts_of(ROW.0) {
        let key = fact.name.as_deref().ok_or(Reason::UnknownForm)?;
        let counts: Counts = super::decode(view, fact)?;
        if readings.insert(key, counts).is_some() {
            return Err(Reason::UnclearLink);
        }
    }
    for store in stores {
        let name = store.name.as_str();
        let place = Place::project().named(name);
        let (before, after, control) = readings.remove(name).unwrap_or_default();
        let mut counts = BTreeMap::new();
        if let Some(n) = before {
            counts.insert("before", n as usize);
        }
        let exempt = store.retain.is_some();
        let matched = after.is_some_and(|n| n > 0);
        // A copy can first appear during deletion. Missing controls prevent
        // a clean result but do not invalidate a positive final read.
        if !control || before.is_none() || after.is_none() || (!matched && before == Some(0)) {
            out.unresolved_item(ROW, place.gap(Reason::NotRecorded));
            counts.insert("unresolved", 1);
        }
        if let Some(n) = after {
            counts.insert("after", n as usize);
            counts.insert("retained", usize::from(exempt && matched));
            if matched && !exempt {
                out.finding(
                    ROW,
                    Finding::new(
                        place,
                        format!("The test found {n} matching records after deletion."),
                    ),
                );
            }
        }
        out.completed_test(ROW, name, counts);
    }
    for name in readings.keys() {
        out.unresolved_item(
            ROW,
            Place::project().named(name).gap(Reason::NothingDeclared),
        );
    }
    Ok(())
}
