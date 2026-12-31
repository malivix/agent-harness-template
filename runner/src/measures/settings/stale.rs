//! Temporary switches still selecting product branches.
mod age;
mod reader;
#[cfg(test)]
pub(super) use age::Added;
pub(super) use reader::note;

use super::{Answers, FileText, MeasureId, NAME, Notes, Reason, View};
use crate::config::declared::{Declared, ProjectOption};
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place, Sides, Value};
use crate::engine::facts::{FileId, NameId};
use crate::engine::{Project, Work};
use crate::measures::shape::functions;
use std::collections::{BTreeMap, HashMap};

pub(super) const ROW: MeasureId = MeasureId("stale-flags");
const BRANCH: u16 = 32;
const DIRECT: u16 = 33;

fn switch(flag: &ProjectOption) -> bool {
    flag.owner.is_some()
        || flag.until.is_some()
        || flag.values.is_empty()
        || (flag.values.len() == 2
            && flag
                .values
                .iter()
                .all(|v| matches!(v.as_str(), "on" | "off" | "true" | "false" | "0" | "1")))
}

pub(super) fn problem(flag: &ProjectOption, today: &str) -> Option<String> {
    if flag.permanent {
        return None;
    }
    let missing = flag.owner.as_deref().is_none_or(|s| s.trim().is_empty());
    let end = flag.until.as_deref();
    match (missing, end) {
        (_, Some(date)) if date < today => Some(format!("expired on {date}")),
        (true, None) => Some("needs an owner and an end date".into()),
        (true, Some(_)) => Some("needs an owner".into()),
        (false, None) => Some("needs an end date".into()),
        (false, Some(_)) => None,
    }
}
#[derive(Default)]
struct Active {
    sites: BTreeMap<NameId, Site>,
    unknown: Vec<Gap>,
}
struct Site {
    file: FileId,
    line: u32,
    count: u64,
    why: String,
}
impl Active {
    fn collect(
        project: &Project,
        declared: &Declared,
        today: &str,
        work: &Work,
    ) -> Result<Self, Reason> {
        let mut active = Self::default();
        let mut due = HashMap::new();
        for flag in &declared.options {
            work.draw(1)?;
            if let Some(why) = problem(flag, today)
                && let Some(id) = project.find(&flag.name)
            {
                due.entry(id).or_insert((why, switch(flag)));
            }
        }
        for record in project.records() {
            work.draw(1 + record.notes.len() as u64)?;
            for note in record
                .notes_of(NAME)
                .iter()
                .filter(|n| matches!(n.kind, BRANCH | DIRECT))
            {
                let Some(id) = note.name else {
                    let file = project
                        .sources()
                        .file(record.file)
                        .ok_or(Reason::PartUnread)?;
                    active.unknown.push(
                        Place::lines(&file.path, LineRange::one(note.line))
                            .gap(Reason::UnknownForm),
                    );
                    continue;
                };
                if let Some((why, boolean)) = due.get(&id)
                    && (note.kind == BRANCH || *boolean)
                {
                    let site = active.sites.entry(id).or_insert_with(|| Site {
                        file: record.file,
                        line: note.line,
                        count: 0,
                        why: why.clone(),
                    });
                    site.count += 1;
                }
            }
        }
        Ok(active)
    }
    fn prior(&self, id: NameId) -> BaseMatch {
        if self.sites.contains_key(&id) {
            BaseMatch::There
        } else if let Some(gap) = self.unknown.first() {
            BaseMatch::NotKnown(gap.clone())
        } else {
            BaseMatch::NotThere
        }
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, now: u64) -> Result<(), Reason> {
    let declared = view.declared()?;
    if declared.options.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    let today = crate::clock::utc_time(now);
    let current = &today[..10];
    let work = view.work();
    let head = Active::collect(view.head(), declared, current, work)?;
    let bases = functions::bases(view)?;
    let old_flags = view.base_declared()?;
    if bases.len() != old_flags.len() {
        return Err(Reason::NoMergeBase);
    }
    let mut previous = Vec::new();
    for (base, flags) in bases.iter().zip(old_flags) {
        previous.push(Active::collect(base, flags, current, work)?);
    }
    out.looked(ROW, declared.options.len() as u64);
    for gap in head.unknown {
        out.unknown(ROW, gap);
    }
    let ages = age::ages(view, &head.sites, now)?;
    for (id, site) in head.sites {
        let file = view.sources().file(site.file).ok_or(Reason::PartUnread)?;
        let place = Place::lines(&file.path, LineRange::one(site.line));
        let flag = view.head().name(id);
        let age = ages.get(&id).map_or_else(
            || "line age unknown".to_owned(),
            |days| format!("line age {days} days"),
        );
        let mut hit = Finding::new(
            place,
            format!(
                "The flag `{flag}` {}. Branch uses {}, {age}. Live values unknown.",
                site.why, site.count
            ),
        );
        hit.at_base = previous.iter().map(|old| old.prior(id)).collect();
        hit.sides = Sides::head(Value::count(site.count));
        out.finding(ROW, hit);
    }
    let complete = |p: &Project| p.records().iter().all(|r| r.gaps.is_empty());
    if view.all_files_available() && complete(view.head()) && bases.iter().all(complete) {
        out.weighed(ROW);
    }
    Ok(())
}
