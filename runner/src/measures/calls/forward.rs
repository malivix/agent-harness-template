//! Questions about a function that only delegates or an interface with at most one implementation.
mod index;
mod syntax;
use super::{
    Answers, Arc, FileRecord, FileText, Finding, FunctionFlags, Gap, HashMap, HashSet, Link,
    MeasureId, NAME, NameId, Notes, Path, PathClass, Place, Project, Reason, RowRef, UnitName,
    View, Work, changed,
};
use crate::engine::facts::{ItemKind, SourceLanguage, TypeForm};
use crate::measures::shape::functions;
use index::Index;
pub(in crate::measures) use syntax::note;
pub(super) const ROW: MeasureId = MeasureId("pass-through-and-lone-interface");

#[derive(Clone, Copy, Hash, Eq, PartialEq, PartialOrd, Ord)]
enum Kind {
    Wrapper(Option<NameId>),
    Interface,
}

#[derive(Hash, Eq, PartialEq, Clone, PartialOrd, Ord)]
struct Key {
    path: Arc<Path>,
    name: NameId,
    kind: Kind,
}
#[derive(Default)]
struct Found {
    hits: Vec<(Key, Finding)>,
    open: std::collections::BTreeMap<Key, Gap>,
    examined: u64,
    complete: bool,
}

impl Found {
    fn interfaces(
        &mut self,
        project: &Project,
        record: &FileRecord,
        index: &Index,
        work: &Work,
    ) -> Result<(), Reason> {
        let file = project
            .sources()
            .file(record.file)
            .ok_or(Reason::PartUnread)?;
        for ty in &record.types {
            if !index::interface(project, record, ty) {
                continue;
            }
            let item = &record.items[ty.item as usize];
            if item.is_local {
                continue;
            }
            self.examined += 1;
            let name = project.name(item.name);
            let key = Key {
                path: Arc::clone(&file.path),
                name: item.name,
                kind: Kind::Interface,
            };
            let place = Place::lines(&file.path, item.lines).named(name);
            let Some(n) = index.count(record, ty, work)? else {
                self.open.insert(key, place.gap(Reason::UnclearLink));
                continue;
            };
            if n <= 1 {
                let word = if n == 1 {
                    "implementation"
                } else {
                    "implementations"
                };
                let text =
                    format!("Project code has {n} {word} of {name}. Is this interface useful?");
                self.hits.push((key, Finding::new(place, text)));
            }
        }
        Ok(())
    }

    fn wrappers(
        &mut self,
        project: &Project,
        record: &FileRecord,
        index: &Index,
        Scan { unit, work }: Scan<'_>,
    ) -> Result<(), Reason> {
        let file = project
            .sources()
            .file(record.file)
            .ok_or(Reason::PartUnread)?;
        let links = project.links(work)?;
        self.examined += record.functions.len() as u64;
        work.draw((record.calls.len() + record.notes.len() + record.parameters.len()) as u64)?;
        for note in record
            .notes_of(unit)
            .iter()
            .filter(|n| n.kind == syntax::FORWARD)
        {
            let call = &record.calls[note.line as usize];
            let f = &record.functions[call.function.ok_or(Reason::PartUnread)?.index()];
            let owner = f.owner.map(|id| record.items[id.index()].name);
            let key = Key {
                path: Arc::clone(&file.path),
                name: f.name,
                kind: Kind::Wrapper(owner),
            };
            let name = project.name(f.name);
            let place = Place::lines(&file.path, f.lines).named(name);
            let at = RowRef {
                file: record.file,
                row: note.line,
            };
            let resolved = match links.target(at) {
                Link::Certain(to) => Some(to),
                Link::Outside(_) | Link::Local => continue,
                Link::Doubtful { .. } | Link::Missing => index.method(project, record, f, call),
            };
            let Some(to) = resolved else {
                self.open.insert(key, place.gap(Reason::UnclearLink));
                continue;
            };
            if to.file == record.file && to.row == f.item {
                continue;
            }
            let destination = project.record(to.file).ok_or(Reason::PartUnread)?;
            let target = &destination.items[to.row as usize];
            if target.kind != ItemKind::Function
                || project
                    .sources()
                    .file(to.file)
                    .is_none_or(|other| other.class != PathClass::Product)
            {
                continue;
            }
            let to_name = project.name(target.name);
            let destination = target.owner.map_or_else(
                || to_name.to_owned(),
                |id| {
                    format!(
                        "{}.{to_name}",
                        project.name(destination.items[id.index()].name)
                    )
                },
            );
            let text = if unit == NAME {
                format!(
                    "{name} forwards every argument to {destination}. Could callers use {destination} directly?"
                )
            } else {
                format!(
                    "{name} forwards every argument to {destination}. Does this layer hide a detail that callers should be free to ignore?"
                )
            };
            self.hits.push((key, Finding::new(place, text)));
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
struct Scan<'a> {
    unit: UnitName,
    work: &'a Work,
}

fn inspect(project: &Project, unit: UnitName, work: &Work) -> Result<Found, Reason> {
    let mut found = Found {
        complete: project.settings().gaps.is_empty(),
        ..Found::default()
    };
    let mut index = Index::default();
    let mut records = Vec::new();
    for product in super::products(project) {
        let (path, record) = product?;
        found.complete &= record.gaps.is_empty();
        index.add(project, path, record, Scan { unit, work })?;
        records.push(record);
    }
    for record in records {
        found.interfaces(project, record, &index, work)?;
        found.wrappers(project, record, &index, Scan { unit, work })?;
    }
    Ok(found)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    compare(view, out, NAME, ROW, &mut |answers, hit| {
        answers.finding(ROW, hit);
    })
}

/// Reuse the same base comparison when selecting the questions for one review.
pub(in crate::measures) fn compare(
    view: &View<'_>,
    out: &mut Answers<'_>,
    unit: UnitName,
    row: MeasureId,
    emit: &mut impl FnMut(&mut Answers<'_>, Finding),
) -> Result<(), Reason> {
    let moves: HashMap<_, _> = changed::moves(view.sources()).collect();
    let rename = |mut key: Key| {
        if let Some(new) = moves.get(key.path.as_ref()) {
            key.path = Arc::clone(new);
        }
        key
    };
    let mut previous = Vec::new();
    let bases = functions::bases(view)?;
    let now = inspect(view.head(), unit, view.work())?;
    let mut complete = now.complete && view.all_files_available();
    for base in bases {
        let old = inspect(base, unit, view.work())?;
        complete &= old.complete;
        previous.push(super::previous(old.hits, old.open, rename));
    }
    out.looked(row, now.examined);
    for (key, gap) in now.open {
        if previous.iter().all(|(_, open)| open.contains_key(&key))
            && changed::change_of(view.sources(), &key.path).is_none()
        {
            out.unknown_before(row, gap);
        } else {
            out.unknown(row, gap);
        }
    }
    for (key, mut hit) in now.hits {
        for (pool, open) in &mut previous {
            hit.at_base
                .push(super::at_base(pool.take(&key), open.get(&key)));
        }
        emit(out, hit);
    }
    if complete {
        out.weighed(row);
    }
    Ok(())
}
