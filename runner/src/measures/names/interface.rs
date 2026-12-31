//! Compatibility of public declarations as written. Type inference and
//! macro expansion belong to the compiler.
mod declared;
mod reports;
mod signature;
mod surface;
pub(super) use surface::note;

use super::visibility;
use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use crate::engine::facts::{
    FileRecord, Function, Item, ItemKind, NameId, PathClass, SourceFile, SourceLanguage, TypeDecl,
    TypeForm, Visibility,
};
use crate::engine::{Project, Work};
use crate::measures::shape::functions;
use crate::measures::{Answers, MeasureId, View};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

pub(super) const ROW: MeasureId = MeasureId("breaking-interface-change");

struct Declaration<'a> {
    surface: surface::Surface,
    file: &'a SourceFile,
    record: &'a FileRecord,
    item: &'a Item,
    function: Option<&'a Function>,
    kind: Option<&'a TypeDecl>,
}

impl Declaration<'_> {
    fn place(&self, project: &Project) -> Place {
        Place::lines(&self.file.path, self.item.lines).named(project.name(self.item.name))
    }
}

type Key<'a> = (&'a Path, Option<NameId>, NameId);
type Index<'a> = BTreeMap<Key<'a>, Vec<Declaration<'a>>>;

fn index<'a>(
    view: &View<'a>,
    project: &'a Project,
    out: &mut Answers<'_>,
) -> Result<Index<'a>, Reason> {
    let work = view.work();
    let mut index = Index::new();
    for record in project.records() {
        work.draw(1)?;
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if file.class != PathClass::Product {
            continue;
        }
        out.looked(ROW, record.items.len() as u64);
        let path = if record.language == SourceLanguage::Go {
            file.path.parent().unwrap_or(&file.path)
        } else {
            &file.path
        };
        work.draw((record.functions.len() + record.types.len() + record.items.len()) as u64)?;
        let functions: HashMap<_, _> = record.functions.iter().map(|f| (f.item, f)).collect();
        let mut extras = surface::read(record, work)?;
        let types: HashMap<_, _> = record.types.iter().map(|t| (t.item, t)).collect();
        for (row, item) in (0..).zip(&record.items) {
            if item.is_local || item.visibility != Visibility::Public {
                continue;
            }
            if let Some(owner) = item.owner.and_then(|id| record.items.get(id.index()))
                && owner.visibility != Visibility::Public
            {
                continue;
            }
            let kind = types.get(&row).copied();
            if kind.is_some_and(|t| t.form == TypeForm::Extension) {
                continue;
            }
            let key = (path, visibility::owner(record, item), item.name);
            let function = functions.get(&row).copied();
            index.entry(key).or_default().push(Declaration {
                surface: extras.remove(&row).unwrap_or_default(),
                file,
                record,
                item,
                function,
                kind,
            });
        }
    }
    Ok(index)
}

fn compatible(
    project: &Project,
    before: &Declaration<'_>,
    after: &[Declaration<'_>],
    work: &Work,
) -> Result<bool, Reason> {
    for now in after {
        work.draw(1)?;
        if before.item.kind != now.item.kind {
            continue;
        }
        if before.item.signature == now.item.signature
            && signature::asynchronous(before) == signature::asynchronous(now)
        {
            return Ok(true);
        }
        let old = project.name(before.item.signature);
        let new = project.name(now.item.signature);
        work.draw((old.len() + new.len()) as u64)?;
        let fits = match before.item.kind {
            ItemKind::Function => signature::function(before, now, old, new),
            ItemKind::Type => signature::kind(before, now),
            ItemKind::Constant | ItemKind::Variable | ItemKind::Module => false,
        };
        if fits {
            return Ok(true);
        }
    }
    Ok(false)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases = functions::bases(view)?;
    out.looked(ROW, 0);
    let reports = reports::Reports::read(view)?;
    let explicit = declared::by_commit(view)?;
    let formats = view.base_formats()?;
    let head = index(view, view.head(), out)?;
    let mut broken = BTreeMap::new();
    for (i, base) in bases.iter().enumerate() {
        let old = formats.get(i).ok_or(Reason::PartUnread)?;
        let releases = declared::Releases::read(view, old, view.formats()?)?;
        for (key, entries) in index(view, base, out)? {
            let now = head.get(&key).map_or(&[][..], Vec::as_slice);
            let entries_count = entries.len();
            // The order of overloads is not their identity. Resolve unchanged
            // forms once before looking at changes that may still be compatible.
            let exact =
                |d: &Declaration<'_>| (d.item.kind, d.item.signature, signature::asynchronous(d));
            let mut kept = HashSet::new();
            if entries_count > 1 {
                view.work().draw(now.len() as u64)?;
                kept.extend(now.iter().map(exact));
            }
            for before in entries {
                view.work().draw(1)?;
                if kept.contains(&exact(&before)) || compatible(base, &before, now, view.work())? {
                    continue;
                }
                let (place, text) = if let Some(current) = now.first() {
                    (
                        current.place(view.head()),
                        "the public signature no longer accepts the old form",
                    )
                } else {
                    (
                        before.place(base),
                        "the public name is no longer available here",
                    )
                };
                let (hit, status) = broken
                    .entry(key)
                    .or_insert_with(|| (Finding::new(place, text), vec![None; bases.len()]));
                status[i] =
                    Some(explicit || releases.covers(&before.file.path, before.record.language));
                if entries_count == 1 {
                    hit.also_reported_by = reports.at(base, &before, now);
                }
                break;
            }
        }
    }
    for (mut finding, status) in broken.into_values() {
        if status.iter().all(|v| *v == Some(true)) {
            out.declared_break(ROW, finding.place);
        } else if status.iter().all(|v| *v == Some(false)) {
            finding.at_base = vec![BaseMatch::NotThere; bases.len()];
            out.finding(ROW, finding);
        } else {
            out.unknown(ROW, finding.place.gap(Reason::UnclearLink));
        }
    }
    Ok(())
}
