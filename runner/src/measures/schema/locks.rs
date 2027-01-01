//! Compare append-only histories. A report adds evidence only at its matching site.

use super::{Answers, BaseMatch, Gap, MeasureId, Reason, View, each_database};
use crate::formats::migration_locks;
use crate::measures::tool_reports::{completed, whole_number};
use std::collections::BTreeSet;
use std::path::Path;

pub(super) const ROW: MeasureId = MeasureId("blocking-migration");

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let reports = sites(view)?;
    each_database(view, out, ROW, |db, head, bases, out| {
        let version = db.version.ok_or_else(|| Gap::whole(Reason::UnknownForm))?;
        let current = head.ordered(db)?;
        if bases.is_empty() {
            return Err(Gap::whole(Reason::NoMergeBase));
        }
        let mut before = 0;
        for base in bases {
            let path = Path::new(&db.migrations);
            if base
                .histories
                .get(path)
                .is_some_and(|h| h.files.is_empty() && h.gap.is_none())
            {
                continue;
            }
            let earlier = base.ordered(db)?;
            for (&old, new) in earlier.iter().zip(&current) {
                view.work()
                    .draw(1 + old.text.len() as u64)
                    .map_err(Gap::whole)?;
                if old.text != new.text || old.path != new.path {
                    return Err(Gap::file(&old.path, Reason::UnknownForm));
                }
            }
            if earlier.len() > current.len() {
                return Err(Gap::whole(Reason::UnknownForm));
            }
            if let (Some(last), Some(next)) = (earlier.last(), current.get(earlier.len()))
                && last.path == next.path
            {
                return Err(Gap::file(&last.path, Reason::UnknownForm));
            }
            before = before.max(earlier.len());
        }
        let findings = migration_locks(&current, before, version, view.work())?;
        out.looked(ROW, (current.len() - before) as u64);
        for (mut hit, index) in findings {
            if index
                && let (Some(path), Some(lines)) = (hit.place.path.as_deref(), hit.place.lines)
                && reports.contains(&(path, lines.first))
            {
                hit.also_reported_by = Some("require-concurrent-index-creation");
            }
            hit.at_base = vec![BaseMatch::NotThere; bases.len()];
            out.finding(ROW, hit);
        }
        Ok(())
    })
}

fn sites<'a>(view: &View<'a>) -> Result<BTreeSet<(&'a Path, u32)>, Reason> {
    let mut sites = BTreeSet::new();
    for fact in completed(view, "tool_reports", "type-and-lint-findings")? {
        if fact.name.as_deref() == Some("require-concurrent-index-creation")
            && whole_number(fact.value) == Some(1)
            && fact.unit.is_none()
            && let (Some(path), Some(line)) = (fact.path.as_deref(), fact.line)
        {
            sites.insert((Path::new(path), line));
        }
    }
    Ok(sites)
}
