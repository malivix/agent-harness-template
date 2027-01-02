//! A search result can show the same client as a file read.
use super::{Answers, MeasureId, View, current, scope::path, session};
use crate::engine::answer::{LineRange, Place, Reason};
use crate::engine::facts::{
    FileId, FileRecord, ImportForm, NameId, RowRef, SideSet, SourceLanguage, Visibility,
};
use crate::measures::changed::moves;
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

/// Number unchanged lines on both sides alike. This distinguishes identical method
/// names and follows a declaration even when the lines above it have moved.
struct Anchors(Vec<(LineRange, u32)>);

impl Anchors {
    fn new(ranges: &[LineRange]) -> Self {
        let mut count = 0;
        Self(
            ranges
                .iter()
                .map(|&range| {
                    count += range.last - range.first + 1;
                    (range, count)
                })
                .collect(),
        )
    }

    fn key(&self, line: u32) -> Option<u32> {
        let at = self.0.partition_point(|(range, _)| range.first <= line);
        if at == 0 {
            return Some(line);
        }
        let (range, count) = self.0.get(at - 1)?;
        if range.last >= line {
            return None;
        }
        line.checked_sub(*count)
    }
}

/// A surviving header can have a change entirely on the old side of the diff.
fn deletions(old: &FileRecord, removed: &[LineRange]) -> HashSet<(u32, NameId)> {
    let anchors = Anchors::new(removed);
    old.functions
        .iter()
        .filter_map(|f| {
            let first = removed.partition_point(|lines| lines.last < f.lines.first);
            let range = removed.get(first)?;
            if !range.touches(f.lines) {
                return None;
            }
            Some((anchors.key(f.lines.first)?, f.name))
        })
        .collect()
}

fn exported(record: &FileRecord, row: u32) -> Result<bool, Reason> {
    let item = record.items.get(row as usize).ok_or(Reason::PartUnread)?;
    Ok(!item.is_local
        && item.visibility == Visibility::Public
        && item.owner.is_none_or(|id| {
            record
                .items
                .get(id.index())
                .is_some_and(|p| p.visibility == Visibility::Public)
        }))
}

fn edits<'a>(
    view: &View<'a>,
    events: &mut Events<'a>,
) -> Result<Vec<(RowRef, LineRange, u64)>, Reason> {
    let [base] = view.bases()? else {
        return Err(Reason::NoMergeBase);
    };
    view.work().draw(2 * view.sources().files.len() as u64)?;
    let indexed = view.indexed_files(SideSet::HEAD);
    let before = view.indexed_files(SideSet::base(0));
    let mut matched = Vec::new();
    for change in &view.change()?.files {
        let path = change.path.as_ref();
        let Some(&(file, source)) = indexed.get(path) else {
            continue;
        };
        if source.language.is_none() {
            continue;
        }
        let record = view.head().record(file).ok_or(Reason::PartUnread)?;
        if source.hidden || !record.gaps.is_empty() {
            return Err(Reason::PartUnread);
        }
        view.work()
            .draw((record.functions.len() + change.added.len() + change.removed.len()) as u64)?;
        let mut deleted = HashSet::new();
        if !change.removed.is_empty() {
            let prior = change.old_path.as_deref().unwrap_or(path);
            let (id, original) = before.get(prior).ok_or(Reason::PartUnread)?;
            let old = base.record(*id).ok_or(Reason::PartUnread)?;
            if original.hidden || !old.gaps.is_empty() {
                return Err(Reason::PartUnread);
            }
            view.work().draw(old.functions.len() as u64)?;
            deleted = deletions(old, &change.removed);
        }
        let anchors = Anchors::new(&change.added);
        let mut starts = HashSet::new();
        for f in &record.functions {
            let line = f.lines.first;
            if !change.touches(f.lines)
                && !anchors
                    .key(line)
                    .is_some_and(|key| deleted.contains(&(key, f.name)))
            {
                continue;
            }
            let at = events.edits.remove(&(path, line));
            if !starts.insert(line) {
                return Err(Reason::NotRecorded);
            }
            if exported(record, f.item)? {
                matched.push((
                    RowRef { file, row: f.item },
                    f.lines,
                    at.ok_or(Reason::NotRecorded)?,
                ));
            }
        }
    }
    if !events.edits.is_empty() {
        return Err(Reason::NotRecorded);
    }
    Ok(matched)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let mut events = read(view)?;
    let targets = edits(view, &mut events)?;
    let head = view.head();
    let imports = named_imports(view)?;
    for (target, lines, at) in targets {
        let source = view.sources().file(target.file).ok_or(Reason::PartUnread)?;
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
            let place = Place::lines(&source.path, lines).named(name);
            out.finding(ROW,current(place,"No read or search showed this client before the edit. Does it still work with the change?"));
        }
    }
    Ok(())
}
