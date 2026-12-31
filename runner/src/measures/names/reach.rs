//! Follow references from entry points, once at each end of the change.
//! A cycle needs a user outside the cycle to keep it alive.

mod lost;
mod reports;

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use crate::engine::facts::{
    FileRecord, FileText, FunctionFlags, ItemKind, NameId, PathClass, RowRef, Visibility,
};
use crate::engine::{Notes, Project, Work};
use crate::formats::Formats;
use crate::measures::shape::functions::{self, Old};
use crate::measures::{Answers, MeasureId, UnitName, View, changed};

pub(super) const UNUSED: MeasureId = MeasureId("unused-code");
pub(super) const LOST: MeasureId = MeasureId("orphans-of-change");
pub(super) const ROWS: [MeasureId; 2] = [UNUSED, LOST];
const REGISTERED: u16 = 2;

/// A decorator or attribute can register a handler without ever calling it.
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let mut marks = Vec::new();
    for (line, text) in (1_u32..).zip(file.text.split(|&byte| byte == b'\n')) {
        let text = text.trim_ascii_start();
        if text.starts_with(b"@") || text.starts_with(b"#[") || text.starts_with(b"//go:") {
            marks.push(line);
        }
    }
    // A decorator can have arguments on several lines. The closing
    // bracket belongs to the same registration.
    let mut token = 0_usize;
    for line in &mut marks {
        let start = file
            .tokens
            .line_starts
            .get((*line - 1) as usize)
            .copied()
            .unwrap_or_default();
        while file
            .tokens
            .start
            .get(token)
            .is_some_and(|byte| *byte < start)
        {
            token += 1;
        }
        while let Some(&at) = file.tokens.start.get(token) {
            if file.tokens.line_of(at) != *line {
                break;
            }
            let end = file.tokens.mate[token] as usize;
            if end > token
                && let Some(&last) = file.tokens.start.get(end)
            {
                *line = file.tokens.line_of(last);
                break;
            }
            token += 1;
        }
    }
    let mut marks = marks.into_iter().peekable();
    for (row, item) in (0..).zip(&file.tree.items) {
        if marks.peek().is_none() {
            break;
        }
        let start = file
            .tokens
            .start
            .get(item.name as usize)
            .ok_or(Reason::UnknownForm)?;
        let line = file.tokens.line_of(*start);
        let mut attached = false;
        while let Some(mark) = marks.next_if(|&n| n <= line) {
            attached |= line - mark <= 1;
        }
        if attached {
            notes.add(REGISTERED, row, None, 1)?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Graph {
    next: HashMap<RowRef, Vec<RowRef>>,
    top: HashSet<RowRef>,
    product: HashSet<RowRef>,
    tests: HashSet<RowRef>,
    test_roots: HashSet<RowRef>,
}

impl Graph {
    fn mark(&mut self, work: &Work) -> Result<(), Reason> {
        for reached in [&mut self.product, &mut self.tests] {
            let mut queue: Vec<_> = reached.iter().copied().collect();
            while let Some(at) = queue.pop() {
                work.draw(1)?;
                if let Some(targets) = self.next.get(&at) {
                    work.draw(targets.len() as u64)?;
                    queue.extend(targets.iter().copied().filter(|next| reached.insert(*next)));
                }
            }
        }
        Ok(())
    }

    fn live(&self, at: RowRef) -> bool {
        self.product.contains(&at) || self.tests.contains(&at)
    }

    fn edge(&mut self, project: &Project, from: RowRef, to: RowRef) -> Result<(), Reason> {
        if from.is_top() {
            self.top.insert(to);
            let file = project
                .sources()
                .file(from.file)
                .ok_or(Reason::PartUnread)?;
            if file.class == PathClass::Test {
                self.tests.insert(to);
            } else {
                self.product.insert(to);
            }
        } else {
            let record = project.record(from.file).ok_or(Reason::PartUnread)?;
            let function = record
                .functions
                .get(from.row as usize)
                .ok_or(Reason::PartUnread)?;
            let caller = RowRef {
                file: from.file,
                row: function.item,
            };
            if caller == to {
                return Ok(());
            }
            self.next.entry(caller).or_default().push(to);
        }

        Ok(())
    }
}

type Key<'a> = (&'a Path, ItemKind, Option<NameId>, NameId);

struct Side<'a> {
    project: &'a Project,
    graph: Graph,
    items: HashMap<Key<'a>, Option<RowRef>>,
    functions: HashMap<RowRef, RowRef>,
    missing: HashSet<NameId>,
    complete: bool,
}

fn configured(
    project: &Project,
    formats: &Formats,
    work: &Work,
) -> Result<HashSet<NameId>, Reason> {
    let mut result = HashSet::new();
    for manifest in &formats.manifests {
        work.draw(1 + manifest.handlers.len() as u64)?;
        result.extend(
            manifest
                .handlers
                .iter()
                .filter_map(|name| project.find(name)),
        );
    }
    for file in &formats.settings {
        work.draw(1)?;
        if !matches!(
            file.path.extension().and_then(|e| e.to_str()),
            Some("toml" | "json" | "ini" | "cfg")
        ) {
            continue;
        }
        for entry in &file.entries {
            work.draw(1)?;
            let text = entry.value.reveal();
            work.draw(text.len() as u64)?;
            for name in text.split(|c: char| !c.is_alphanumeric() && c != '_') {
                if let Some(id) = project.find(name) {
                    result.insert(id);
                }
            }
        }
    }
    Ok(result)
}

/// Without a manifest even a sibling module may have no import edge.
/// A plain module declaration introduces no new name in the other file.
/// Require exactly one of the two standard source locations on this side.
fn module_read(
    project: &Project,
    record: &FileRecord,
    import: &crate::engine::facts::Import,
) -> bool {
    if import.form != crate::engine::facts::ImportForm::Module || import.file.is_some() {
        return false;
    }
    let files = &project.sources().files;
    let Some(source) = project.sources().file(record.file) else {
        return false;
    };
    let path = &source.path;
    let Some(folder) = path.parent() else {
        return false;
    };
    if !matches!(
        path.file_name().and_then(|f| f.to_str()),
        Some("lib.rs" | "main.rs" | "mod.rs")
    ) {
        return false;
    }
    let name = project.name(import.path);
    let read = |candidate: &Path| {
        let first = files.partition_point(|file| &*file.path < candidate);
        files[first..]
            .iter()
            .take_while(|file| &*file.path == candidate)
            .enumerate()
            .any(|(offset, _)| {
                u32::try_from(first + offset)
                    .ok()
                    .and_then(|id| project.record(crate::engine::facts::FileId(id)))
                    .is_some()
            })
    };
    read(&folder.join(format!("{name}.rs"))) != read(&folder.join(name).join("mod.rs"))
}

impl<'a> Side<'a> {
    fn read(project: &'a Project, formats: &Formats, work: &Work) -> Result<Self, Reason> {
        let mut own = Self {
            project,
            graph: Graph::default(),
            items: HashMap::new(),
            functions: HashMap::new(),
            missing: HashSet::new(),
            complete: project.settings().gaps.is_empty() && formats.gaps.is_empty(),
        };
        for edge in &project.imports(work)?.unresolved {
            work.draw(1)?;
            let record = project.record(edge.from).ok_or(Reason::PartUnread)?;
            let import = record
                .imports
                .get(edge.import as usize)
                .ok_or(Reason::PartUnread)?;
            let names = import.names.of(&record.import_names);
            if names.is_empty() && !module_read(project, record, import) {
                own.complete = false;
            }
            for name in names {
                work.draw(1)?;
                own.missing.insert(name.name);
                own.missing.insert(name.here);
                if project.name(name.name) == "*" {
                    own.complete = false;
                }
            }
        }
        let mut keep = configured(project, formats, work)?;
        for record in project.records() {
            work.draw(1 + record.text_uses.len() as u64 + record.exports.len() as u64)?;
            keep.extend(record.text_uses.iter().map(|name| name.name()));
            keep.extend(record.exports.iter().map(|name| name.name));
        }
        for record in project.records() {
            own.read_file(record, &keep, work)?;
        }
        own.graph.mark(work)?;
        Ok(own)
    }

    fn read_file(
        &mut self,
        record: &FileRecord,
        keep: &HashSet<NameId>,
        work: &Work,
    ) -> Result<(), Reason> {
        let uses = self.project.uses(work)?;
        let file = record.file;
        let source = self
            .project
            .sources()
            .file(file)
            .ok_or(Reason::PartUnread)?;
        self.complete &= record.gaps.is_empty();
        for (row, f) in (0..).zip(&record.functions) {
            work.draw(1)?;
            let at = RowRef { file, row: f.item };
            self.functions.insert(at, RowRef { file, row });
            if f.flags.has(FunctionFlags::TEST) {
                self.graph.test_roots.insert(at);
                self.graph.tests.insert(at);
            }
        }
        for note in record.notes_of(UnitName("names")) {
            work.draw(1)?;
            let at = RowRef {
                file,
                row: note.line,
            };
            if note.kind == REGISTERED
                && !self.graph.test_roots.contains(&at)
                && source.class != PathClass::Test
            {
                self.graph.product.insert(at);
            }
        }
        for (row, item) in (0..).zip(&record.items) {
            work.draw(1)?;
            let at = RowRef { file, row };
            let name = self.project.name(item.name);
            let owner = super::visibility::owner(record, item);
            let key = (&*source.path, item.kind, owner, item.name);
            self.items
                .entry(key)
                .and_modify(|slot| *slot = None)
                .or_insert(Some(at));
            let (users, possible) = uses.direct_users(at).ok_or(Reason::PartUnread)?;
            work.draw(users.len() as u64)?;
            for &user in users {
                self.graph.edge(self.project, user, at)?;
            }
            if source.class == PathClass::Test || self.graph.test_roots.contains(&at) {
                self.graph.tests.insert(at);
            } else if item.visibility == Visibility::Public
                || matches!(name, "main" | "init" | "__main__" | "constructor")
                || keep.contains(&item.name)
                || !possible.is_empty()
                || uses.has_shared_user(at)
                || !source.class.may_get_finding()
            {
                self.graph.product.insert(at);
            }
        }
        Ok(())
    }

    fn previous(&self, base: &Self, index: usize, at: RowRef) -> Result<Option<RowRef>, Reason> {
        let file = self
            .project
            .sources()
            .file(at.file)
            .ok_or(Reason::PartUnread)?;
        if file.side.has(crate::engine::facts::SideSet::base(index)) {
            return Ok(Some(at));
        }
        if let Some(&function) = self.functions.get(&at) {
            match functions::old(base.project, index, function, file) {
                Old::At(old, _) => {
                    let f = base
                        .project
                        .record(old.file)
                        .and_then(|r| r.functions.get(old.row as usize))
                        .ok_or(Reason::PartUnread)?;
                    return Ok(Some(RowRef {
                        file: old.file,
                        row: f.item,
                    }));
                }
                Old::Absent => return Ok(None),
                Old::Unknown => {}
            }
        }
        let record = self.project.record(at.file).ok_or(Reason::PartUnread)?;
        let item = record
            .items
            .get(at.row as usize)
            .ok_or(Reason::PartUnread)?;
        let path = changed::change_of(self.project.sources(), &file.path)
            .and_then(|f| f.old_path.as_deref())
            .unwrap_or(&file.path);
        let key = (
            path,
            item.kind,
            super::visibility::owner(record, item),
            item.name,
        );
        base.items
            .get(&key)
            .map(|row| row.ok_or(Reason::UnclearLink))
            .transpose()
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let reports = reports::Reports::read(view)?;
    let head = Side::read(view.head(), view.formats()?, work)?;
    let formats = view.base_formats()?;
    let old = functions::bases(view)?
        .iter()
        .enumerate()
        .map(|(i, base)| Side::read(base, formats.get(i).ok_or(Reason::PartUnread)?, work))
        .collect::<Result<Vec<_>, Reason>>()?;
    for row in ROWS {
        if out.is_due(row) {
            compare(view, out, row, (&head, &old), &reports)?;
        }
    }
    Ok(())
}

fn compare(
    view: &View<'_>,
    out: &mut Answers<'_>,
    row: MeasureId,
    (head, old): (&Side<'_>, &[Side<'_>]),
    reports: &reports::Reports<'_>,
) -> Result<(), Reason> {
    let lost = if row == LOST {
        lost::find(head, old, view.work())?
    } else {
        HashSet::new()
    };
    out.looked(row, 0);
    for record in head.project.records() {
        view.work().draw(1)?;
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if !out.reads(row, record.language) || file.class != PathClass::Product {
            continue;
        }
        out.looked(row, 1);
        for (i, item) in (0..).zip(&record.items) {
            view.work().draw(1)?;
            let at = RowRef {
                file: record.file,
                row: i,
            };
            if item.is_local
                || item.kind == ItemKind::Module
                || head.graph.product.contains(&at)
                || head.graph.test_roots.contains(&at)
            {
                continue;
            }
            if head.graph.tests.contains(&at) {
                if row == UNUSED {
                    let name = head.project.name(item.name);
                    out.test_only(row, Place::lines(&file.path, item.lines).named(name));
                }
                continue;
            }
            let qualifies = if row == LOST {
                lost.contains(&at)
            } else {
                is_new(view.work(), head, old, at)?
            };
            if qualifies {
                let name = head.project.name(item.name);
                let place = Place::lines(&file.path, item.lines).named(name);
                if head.missing.contains(&item.name)
                    || old.iter().any(|side| side.missing.contains(&item.name))
                {
                    out.unknown(row, place.gap(Reason::UnclearLink));
                    continue;
                }
                let message = if row == UNUSED {
                    "no entry point reaches this new name"
                } else {
                    "the change removed the last route to this name"
                };
                let mut hit = Finding::new(place, message);
                if let Some(rule) = reports.at(&file.path, item.lines.first, name) {
                    hit.text = format!("{message} ({rule} also reports it)");
                }
                hit.at_base = vec![BaseMatch::NotThere; old.len()];
                out.finding(row, hit);
            }
        }
    }
    if head.complete
        && old.iter().all(|side| side.complete)
        && view.list_gaps().next().is_none()
        && view.unread_files().is_empty()
        && view.sources().modules.is_empty()
    {
        out.weighed(row);
    }
    Ok(())
}

fn is_new(work: &Work, head: &Side<'_>, old: &[Side<'_>], at: RowRef) -> Result<bool, Reason> {
    for (index, base) in old.iter().enumerate() {
        work.draw(1)?;
        if head.previous(base, index, at)?.is_some() {
            return Ok(false);
        }
    }
    Ok(true)
}
