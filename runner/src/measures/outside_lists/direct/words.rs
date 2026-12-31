//! Advise on a new direct declaration without prescribing a different package.
use super::{Answers, MeasureId, NAME, Reason, View};
use crate::adapters::Spelling;
use crate::engine::answer::{BaseMatch, Finding};
use std::collections::BTreeSet;

pub(in crate::measures::outside_lists) const ROW: MeasureId = MeasureId("look-alike-package");

pub(in crate::measures::outside_lists) fn answer(
    view: &View<'_>,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    let choices = super::checked(ROW, view, out)?;
    if choices.selected.is_empty() {
        return Ok(());
    }
    let locks = super::check_locks(ROW, view, out, view.formats()?, &choices);
    let bases = view.base_formats()?;
    let evidence = view.evidence(NAME.0)?;
    let stamp = crate::clock::utc_time(crate::clock::now());
    let mut origin = None;
    let readings = crate::measures::package_records::read(
        evidence,
        ROW,
        &choices.keys(),
        Reason::ItemLeftOut,
        |key, fact| {
            let record = Spelling::read(key, fact, view.work())?;
            if !evidence.tree.is_empty() && record.date != stamp[..10] {
                return Err(Reason::ListTooOld);
            }
            let tag = (record.date.clone(), record.source.clone(), record.long_from);
            if origin
                .replace(tag.clone())
                .is_some_and(|earlier| earlier != tag)
            {
                return Err(Reason::UnknownForm);
            }
            Ok(record)
        },
    )?;
    let accepted = answers(view, origin.as_ref())?;
    let mut usable = BTreeSet::new();
    for (key, path) in choices.selected.values() {
        view.work().draw(1)?;
        if matches!(locks.get(path), Some(Ok(()))) {
            usable.insert(key.clone());
        }
    }
    for (place, (key, path)) in choices.selected {
        view.work().draw(1)?;
        if let Some(Err(reason)) = locks.get(&path) {
            let gap = if usable.contains(&key) {
                place.gap(*reason)
            } else {
                crate::measures::tool_reports::gap(&key, *reason)
            };
            out.unresolved_item(ROW, gap);
            continue;
        }
        let Some(reading) = readings.get(key.as_str()) else {
            return Err(Reason::ItemLeftOut);
        };
        let record = match reading {
            Ok(item) => item,
            Err(reason) => {
                out.unresolved_item(ROW, crate::measures::tool_reports::gap(&key, *reason));
                continue;
            }
        };
        out.looked(ROW, 1);
        if !record.near.is_empty() {
            let mut note = format!(
                "check the spelling of this new dependency against {} in {} on {}",
                record.near, record.source, record.date
            );
            if accepted.contains(key.as_str()) {
                out.informational(ROW, &place);
                note.push_str(", reason already recorded");
            }
            let mut finding = Finding::new(place, note);
            finding.at_base = vec![BaseMatch::NotThere; bases.len()];
            out.finding(ROW, finding);
        }
    }
    out.weighed(ROW);
    Ok(())
}

fn answers<'a>(
    view: &View<'a>,
    origin: Option<&(String, String, usize)>,
) -> Result<BTreeSet<&'a str>, Reason> {
    let mut accepted = BTreeSet::new();
    if let Some((date, _, _)) = origin
        && let Some(entries) = view.optional_declarations()?
    {
        for entry in &entries.allowed {
            view.work().draw(1)?;
            if entry.row == ROW.0
                && !entry.reason.trim().is_empty()
                && entry
                    .until
                    .as_deref()
                    .is_none_or(|d| crate::adapters::release_day(d).is_ok() && d >= date.as_str())
            {
                accepted.insert(entry.place.as_str());
            }
        }
    }
    Ok(accepted)
}
