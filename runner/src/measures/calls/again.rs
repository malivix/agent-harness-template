//! Questions about new functions that use the same rare helpers as an existing one.
use super::{
    Answers, BaseMatch, FileRecord, Finding, FunctionFlags, HashMap, Link, MeasureId, NameId,
    PathClass, Place, Project, Reason, RowRef, View, Work,
};
use crate::engine::CallLinks;
use crate::engine::answer::PairKind;
use crate::engine::facts::SourceFile;
use crate::measures::shape::functions::{self, Old};
use std::collections::{BTreeMap, BTreeSet};

pub(super) const ROW: MeasureId = MeasureId("function-written-again");

#[derive(Default)]
struct Calls {
    names: BTreeSet<NameId>,
    uncommon: usize,
    unknown: bool,
}

struct Body {
    place: Place,
    name: NameId,
    calls: Calls,
    new: bool,
}

fn calls(project: &Project, links: &CallLinks, record: &FileRecord) -> Result<Vec<Calls>, Reason> {
    let mut groups = Vec::new();
    groups.resize_with(record.functions.len(), Calls::default);
    for (row, call) in (0..).zip(&record.calls) {
        let Some(owner) = call.function else { continue };
        let group = &mut groups[owner.index()];
        let at = RowRef {
            file: record.file,
            row,
        };
        match links.target(at) {
            Link::Certain(target) => {
                let other = project.record(target.file).ok_or(Reason::PartUnread)?;
                group.names.insert(other.items[target.row as usize].name);
            }
            Link::Doubtful { .. } | Link::Missing | Link::Local => group.unknown = true,
            Link::Outside(name) => {
                group.names.insert(name);
            }
        }
    }
    Ok(groups)
}

fn is_new(bases: &[Project], at: RowRef, file: &SourceFile) -> Option<bool> {
    let mut present = false;
    for (i, base) in bases.iter().enumerate() {
        match functions::old(base, i, at, file) {
            Old::At(_, PairKind::Guessed) | Old::Unknown => return None,
            Old::At(..) => present = true,
            Old::Absent => {}
        }
    }
    Some(!present)
}

#[derive(Default)]
struct Index {
    bodies: Vec<Body>,
    by_name: HashMap<NameId, Vec<usize>>,
    complete: bool,
}

impl Index {
    fn build(view: &View<'_>) -> Result<Self, Reason> {
        let head = view.head();
        let bases = functions::bases(view)?;
        let work = view.work();
        let links = head.links(work)?;
        let mut index = Self {
            complete: view.all_files_available() && head.settings().gaps.is_empty(),
            ..Self::default()
        };
        for record in head.records() {
            let file = head.sources().file(record.file).ok_or(Reason::PartUnread)?;
            if file.class != PathClass::Product {
                continue;
            }
            work.draw(1 + record.functions.len() as u64 + record.calls.len() as u64)?;
            index.complete &= record.gaps.is_empty();
            let groups = calls(head, links, record)?;
            for (row, (f, mut group)) in (0..).zip(record.functions.iter().zip(groups)) {
                if f.flags.has(FunctionFlags::TEST) || f.flags.has(FunctionFlags::NO_BODY) {
                    continue;
                }
                let at = RowRef {
                    file: record.file,
                    row,
                };
                let new = is_new(bases, at, file);
                group.unknown |= new.is_none() || f.flags.has(FunctionFlags::UNREAD_PART);
                for name in &group.names {
                    index
                        .by_name
                        .entry(*name)
                        .or_default()
                        .push(index.bodies.len());
                }
                index.bodies.push(Body {
                    name: f.name,
                    place: Place::lines(&file.path, f.lines).named(head.name(f.name)),
                    calls: group,
                    new: new.unwrap_or(true),
                });
            }
        }
        let max = index.bodies.len() / 20;
        index.by_name.retain(|_, sites| sites.len() <= max);
        for body in &mut index.bodies {
            work.draw(body.calls.names.len() as u64)?;
            body.calls.uncommon = body
                .calls
                .names
                .iter()
                .filter(|n| index.by_name.contains_key(n))
                .count();
        }
        Ok(index)
    }

    fn matches(&self, new: &Body, work: &Work) -> Result<BTreeMap<usize, usize>, Reason> {
        let mut counts = BTreeMap::new();
        for name in &new.calls.names {
            let Some(sites) = self.by_name.get(name) else {
                continue;
            };
            work.draw(sites.len() as u64)?;
            for &i in sites {
                let old = &self.bodies[i];
                if !old.new && !new.calls.names.contains(&old.name) {
                    *counts.entry(i).or_default() += 1;
                }
            }
        }
        Ok(counts)
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let index = Index::build(view)?;
    let bases = view.bases()?;
    let head = view.head();
    for new in index.bodies.iter().filter(|b| b.new) {
        if new.calls.unknown {
            out.unknown(ROW, new.place.gap(Reason::UnclearLink));
            continue;
        }
        for (i, hits) in index.matches(new, view.work())? {
            let old = &index.bodies[i];
            let total = old.calls.uncommon;
            if total < 3 || hits * 5 < total * 4 {
                continue;
            }
            if old.calls.unknown {
                out.unknown(ROW, old.place.gap(Reason::UnclearLink));
                continue;
            }
            let text = format!(
                "{} calls {hits} of {total} uncommon helpers used by {}. Can it reuse that function?",
                head.name(new.name),
                head.name(old.name)
            );
            let mut finding = Finding::new(new.place.clone(), text);
            finding.at_base = vec![BaseMatch::NotThere; bases.len()];
            finding.links.certain = hits as u64;
            out.finding(ROW, finding);
        }
    }
    out.looked(ROW, index.bodies.len() as u64);
    if index.complete {
        out.weighed(ROW);
    }
    Ok(())
}
