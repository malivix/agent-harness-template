//! Match application reads to declarations by full key on each side.
mod declarations;

use super::{Answers, MeasureId, Reason, View, keys};
use crate::engine::Project;
use crate::engine::answer::{BaseMatch, Finding, Gap, LineRange, Place, Sides, Value};
use crate::engine::facts::{NameId, SideSet};
use crate::measures::shape::functions;
use std::collections::{BTreeMap, HashSet};

pub(super) const ROW: MeasureId = MeasureId("undeclared-config-keys");

#[derive(Default)]
struct Reads {
    sites: BTreeMap<NameId, (Place, u64)>,
    gaps: Vec<Gap>,
    examined: u64,
}
impl Reads {
    fn missing(view: &View<'_>, project: &Project, side: SideSet) -> Result<Self, Reason> {
        let mut reads = Self::default();
        let mut config = HashSet::new();
        for record in project.records() {
            view.work().draw(1 + record.notes.len() as u64)?;
            let file = project
                .sources()
                .file(record.file)
                .ok_or(Reason::PartUnread)?;
            reads.examined += keys::system_reads(record);
            for note in keys::sites(record) {
                reads.examined += 1;
                let place = Place::lines(&file.path, LineRange::one(note.line));
                let Some(id) = note.name else {
                    reads.gaps.push(place.gap(Reason::UnknownForm));
                    continue;
                };
                if keys::config(note) {
                    config.insert(id);
                }
                let hit = reads.sites.entry(id).or_insert((place, 0));
                hit.1 += u64::from(!keys::has_default(note));
            }
        }
        if !reads.sites.is_empty() {
            let mut listed = HashSet::new();
            declarations::visit(
                view,
                side,
                |word| {
                    if let Some(id) = project.find(word) {
                        reads.sites.remove(&id);
                    }
                },
                |field| {
                    if let Some(id) = project.find(field) {
                        listed.insert(id);
                    }
                },
            )?;
            for id in listed.difference(&config) {
                reads.sites.remove(id);
            }
        }
        Ok(reads)
    }
    fn prior(&self, id: NameId) -> BaseMatch {
        if self.sites.contains_key(&id) {
            BaseMatch::There
        } else if let Some(gap) = self.gaps.first() {
            BaseMatch::NotKnown(gap.clone())
        } else {
            BaseMatch::NotThere
        }
    }
}
pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases = functions::bases(view)?;
    let head = Reads::missing(view, view.head(), SideSet::HEAD)?;
    out.looked(ROW, head.examined);
    for gap in head.gaps {
        out.unknown(ROW, gap);
    }
    if !head.sites.is_empty() {
        let mut previous = Vec::new();
        for (i, base) in bases.iter().enumerate() {
            previous.push(Reads::missing(view, base, SideSet::base(i))?);
        }
        for (id, (at, required)) in head.sites {
            let key = view.head().name(id);
            let detail = if required == 0 {
                "Every read has a default."
            } else {
                "At least one read has no default."
            };
            let mut hit = Finding::new(
                at,
                format!(
                    "Declare `{key}` in an example, a manifest, a workflow or the docs. {detail}"
                ),
            );
            hit.sides = Sides::head(Value::count(required));
            hit.at_base = previous.iter().map(|old| old.prior(id)).collect();
            out.finding(ROW, hit);
        }
    }
    let complete = |p: &Project| p.records().iter().all(|r| r.gaps.is_empty());
    if view.all_files_available() && complete(view.head()) && bases.iter().all(complete) {
        out.weighed(ROW);
    }
    Ok(())
}
