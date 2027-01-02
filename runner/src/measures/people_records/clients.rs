//! A search result can show the same client as a file read.
use super::{Answers, MeasureId, View, current, scope::path, session};
use crate::engine::answer::{Place, Reason};
use crate::engine::facts::{
    FileId, ImportForm, NameId, RowRef, SideSet, SourceLanguage, Visibility,
};
use crate::measures::changed::{change_of, moves};
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

pub(super) const ROW: MeasureId = MeasureId("facts-at-hand");

#[derive(Default)]
struct Events<'a> {
    edits: BTreeMap<(&'a Path, u32), u64>,
    seen: HashMap<&'a Path, u64>,
}

fn read<'a>(view: &View<'a>) -> Result<Events<'a>, Reason> {
    let events = &session(view)?.events;
    if view.bases()?.len() != 1 {
        return Err(Reason::NoMergeBase);
    }
    if !view.all_files_available() {
        return Err(Reason::PartUnread);
    }
    view.change()?;
    let renamed: HashMap<&Path, &Path> = moves(view.sources())
        .map(|(old, new)| (old, new.as_ref()))
        .collect();
    let mut positions = HashSet::new();
    let mut observed = Events::default();
    for (pos, kind, file, line) in events {
        view.work().draw(1)?;
        if !positions.insert(pos) {
            return Err(Reason::NotRecorded);
        }
        let key = Path::new(path(file)?);
        let key = renamed.get(key).copied().unwrap_or(key);
        let earliest = |at: &mut u64| *at = (*at).min(*pos);
        match (kind.as_str(), *line) {
            ("read" | "search", 0) => {
                observed
                    .seen
                    .entry(key)
                    .and_modify(earliest)
                    .or_insert(*pos);
            }
            ("edit", 1..) => {
                observed
                    .edits
                    .entry((key, *line))
                    .and_modify(earliest)
                    .or_insert(*pos);
            }
            _ => return Err(Reason::NotRecorded),
        }
    }
    if observed.edits.is_empty() {
        return Err(Reason::NotRecorded);
    }
    Ok(observed)
}

type Imports = HashMap<(FileId, NameId), BTreeSet<FileId>>;

/// A named import relies on the export even when no call uses the binding.
fn named_imports(view: &View<'_>) -> Result<Imports, Reason> {
    let head = view.head();
    let graph = head.imports(view.work())?;
    let mut found = Imports::new();
    for edge in &graph.edges {
        view.work().draw(1)?;
        let record = head.record(edge.from).ok_or(Reason::PartUnread)?;
        let import = record
            .imports
            .get(edge.import as usize)
            .ok_or(Reason::PartUnread)?;
        if import.form != ImportForm::Path
            || edge.to == edge.from
            || record.language == SourceLanguage::Go
        {
            continue;
        }
        for name in import.names.of(&record.import_names) {
            view.work().draw(1)?;
            found
                .entry((edge.to, name.name))
                .or_default()
                .insert(edge.from);
        }
    }
    Ok(found)
}

fn clients(view: &View<'_>, item: RowRef, imports: &Imports) -> Result<BTreeSet<FileId>, Reason> {
    let head = view.head();
    let work = view.work();
    let uses = head.uses(work)?;
    let (users, certainty) = uses.users(item).ok_or(Reason::UnclearLink)?;
    if !certainty.is_clear() {
        return Err(Reason::UnclearLink);
    }
    let calls = head.links(work)?.callers(item);
    work.draw(certainty.certain + calls.len() as u64)?;
    let files = users.map(|u| u.file).chain(calls.iter().map(|u| u.file));
    let mut result: BTreeSet<_> = files.filter(|id| *id != item.file).collect();
    let declaration = head.item(item).ok_or(Reason::PartUnread)?;
    if declaration.owner.is_none()
        && let Some(importers) = imports.get(&(item.file, declaration.name))
    {
        work.draw(importers.len() as u64)?;
        result.extend(importers);
    }
    Ok(result)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let events = read(view)?;
    view.work().draw(view.sources().files.len() as u64)?;
    let indexed = view.indexed_files(SideSet::HEAD);
    let head = view.head();
    let imports = named_imports(view)?;
    for ((path, line), at) in events.edits {
        let (file, source) = indexed.get(path).ok_or(Reason::NotRecorded)?;
        let change = change_of(view.sources(), path).ok_or(Reason::NotRecorded)?;
        let record = head.record(*file).ok_or(Reason::PartUnread)?;
        if source.hidden || !record.gaps.is_empty() {
            return Err(Reason::PartUnread);
        }
        view.work().draw(record.functions.len() as u64)?;
        let mut functions = record.functions.iter().filter(|f| f.lines.first == line);
        let f = functions.next().ok_or(Reason::NotRecorded)?;
        if functions.next().is_some() || !change.touches(f.lines) {
            return Err(Reason::NotRecorded);
        }
        let item = record
            .items
            .get(f.item as usize)
            .ok_or(Reason::PartUnread)?;
        if item.is_local
            || item.visibility != Visibility::Public
            || item.owner.is_some_and(|id| {
                record
                    .items
                    .get(id.index())
                    .is_none_or(|parent| parent.visibility != Visibility::Public)
            })
        {
            continue;
        }
        let target = RowRef {
            file: *file,
            row: f.item,
        };
        let files = clients(view, target, &imports)?;
        out.looked(ROW, 1);
        for id in files {
            let client = view.sources().file(id).ok_or(Reason::PartUnread)?;
            if client.hidden || head.record(id).is_none_or(|r| !r.gaps.is_empty()) {
                return Err(Reason::PartUnread);
            }
            if events
                .seen
                .get(client.path.as_ref())
                .is_some_and(|pos| *pos < at)
            {
                continue;
            }
            let name = client.path.to_str().ok_or(Reason::NotText)?;
            let place = Place::lines(&source.path, f.lines).named(name);
            out.finding(ROW,current(place,"No read or search showed this client before the edit. Does it still work with the change?"));
        }
    }
    Ok(())
}
