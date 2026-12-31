//! Which newly available names have a use that needs the wider access?

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::engine::answer::{BaseMatch, Finding, Place, Reason};
use crate::engine::facts::{
    FileId, FileRecord, FunctionFlags, ImportForm, ImportName, Item, ItemKind, NameId, PathClass,
    RowRef, SourceLanguage, Visibility,
};
use crate::engine::{EntryKind, NameUses, Project};
use crate::measures::{Answers, MeasureId, View, changed};

pub(super) const WIDE: MeasureId = MeasureId("visibility-wider-than-use");
pub(super) const OPENED: MeasureId = MeasureId("doors-opened-unused");

pub(super) const ROWS: [MeasureId; 2] = [WIDE, OPENED];

fn root(path: &Path, language: SourceLanguage) -> bool {
    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or_default();
    match language {
        SourceLanguage::Rust => name == "lib",
        SourceLanguage::Python => name == "__init__",
        SourceLanguage::Go => path.parent() == Some(Path::new("")),
        SourceLanguage::Script | SourceLanguage::JavaScript | SourceLanguage::TypeScript => {
            name == "index"
        }
    }
}

/// A change of access changes the spelling itself in two languages.
fn narrower(project: &Project, language: SourceLanguage, name: &str) -> Option<NameId> {
    match language {
        SourceLanguage::Python => project.find(&format!("_{name}")),
        SourceLanguage::Go => {
            let first = name.chars().next().filter(|ch| ch.is_uppercase())?;
            let rest = &name[first.len_utf8()..];
            project.find(&format!("{}{rest}", first.to_lowercase()))
        }
        SourceLanguage::Rust
        | SourceLanguage::TypeScript
        | SourceLanguage::Script
        | SourceLanguage::JavaScript => None,
    }
}

type Key<'a> = (&'a Path, ItemKind, Option<NameId>, NameId);

pub(super) fn owner(record: &FileRecord, item: &Item) -> Option<NameId> {
    record
        .items
        .get(item.owner?.index())
        .map(|scope| scope.name)
}

/// A file is a module except in Go, where the package can use even a
/// lower-case name. In Rust a crate already has access to a package item.
fn outside(path: &Path, user: &Path, language: SourceLanguage, before: Visibility) -> bool {
    if path == user {
        return false;
    }
    match language {
        SourceLanguage::Go => path.parent() != user.parent(),
        SourceLanguage::Rust if before == Visibility::Package => {
            let source = path.ancestors().find(|dir| dir.ends_with("src"));
            source.is_none_or(|dir| !user.starts_with(dir))
        }
        SourceLanguage::Rust
        | SourceLanguage::Python
        | SourceLanguage::TypeScript
        | SourceLanguage::Script
        | SourceLanguage::JavaScript => true,
    }
}

struct Side<'a> {
    project: &'a Project,
    uses: &'a NameUses,
    items: HashMap<Key<'a>, Option<RowRef>>,
    exports: HashSet<(FileId, NameId)>,
    all: HashSet<FileId>,
    roots: HashSet<&'a Path>,
    uncertain: HashSet<NameId>,
    complete: bool,
}

impl<'a> Side<'a> {
    fn read(view: &View<'a>, project: &'a Project) -> Result<Self, Reason> {
        let work = view.work();
        let mut complete = project.settings().gaps.is_empty();
        let roots = library_roots(view, project)?;
        let mut items = HashMap::new();
        let mut exports = HashSet::new();
        let mut all = HashSet::new();
        for record in project.records() {
            work.draw(1)?;
            let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
            complete &= record.gaps.is_empty();
            for (row, item) in (0..).zip(&record.items) {
                work.draw(1)?;
                if item.is_local {
                    continue;
                }
                let key = (&*file.path, item.kind, owner(record, item), item.name);
                items
                    .entry(key)
                    .and_modify(|entry| *entry = None)
                    .or_insert(Some(RowRef {
                        file: record.file,
                        row,
                    }));
            }
        }
        let graph = project.imports(work)?;
        let mut uncertain = HashSet::new();
        for missing in &graph.unresolved {
            work.draw(1)?;
            let Some(Imported { hands_on, names }) =
                imported(project, missing.from, missing.import)?
            else {
                continue;
            };
            if hands_on && names.is_empty() {
                complete = false;
            }
            for name in names {
                work.draw(1)?;
                if project.name(name.name) == "*" {
                    complete = false;
                }
                uncertain.insert(name.name);
            }
        }
        for edge in &graph.edges {
            work.draw(1)?;
            if !edge.hands_on {
                continue;
            }
            let Some(Imported { names, .. }) = imported(project, edge.from, edge.import)? else {
                continue;
            };
            if names.is_empty() {
                all.insert(edge.to);
            }
            for name in names {
                work.draw(1)?;
                if project.name(name.name) == "*" {
                    all.insert(edge.to);
                }
                exports.insert((edge.to, name.name));
            }
        }
        Ok(Self {
            project,
            uses: project.uses(work)?,
            items,
            exports,
            all,
            roots,
            uncertain,
            complete,
        })
    }

    fn item(&self, at: RowRef) -> Result<&Item, Reason> {
        self.project
            .record(at.file)
            .and_then(|r| r.items.get(at.row as usize))
            .ok_or(Reason::PartUnread)
    }

    fn previous(
        &self,
        path: &'a Path,
        record: &FileRecord,
        item: &Item,
    ) -> Result<Option<RowRef>, Reason> {
        let find = |name| {
            self.items
                .get(&(path, item.kind, owner(record, item), name))
        };
        let other =
            || narrower(self.project, record.language, self.project.name(item.name)).and_then(find);
        find(item.name)
            .or_else(other)
            .map(|entry| entry.ok_or(Reason::UnclearLink))
            .transpose()
    }

    fn users(
        &self,
        view: &View<'a>,
        at: RowRef,
        before: Visibility,
    ) -> Result<HashSet<&'a Path>, Reason> {
        let path = |id| {
            view.sources()
                .file(id)
                .map(|f| &*f.path)
                .ok_or(Reason::PartUnread)
        };
        let source = path(at.file)?;
        let language = self
            .project
            .record(at.file)
            .ok_or(Reason::PartUnread)?
            .language;
        let (users, _) = self.uses.users(at).ok_or(Reason::UnclearLink)?;
        let mut places = HashSet::new();
        for user in users {
            view.work().draw(1)?;
            let place = path(user.file)?;
            if outside(source, place, language, before) {
                places.insert(place);
            }
        }
        Ok(places)
    }
}

/// A currently visible item must be new or wider at every best merge base.
/// For an existing item, a use that was already possible buys no extra access.
fn unnecessary<'a>(
    view: &View<'a>,
    head: &Side<'a>,
    old: &[Side<'a>],
    row: MeasureId,
    at: RowRef,
) -> Result<bool, Reason> {
    let record = head.project.record(at.file).ok_or(Reason::PartUnread)?;
    let path = &*view.sources().file(at.file).ok_or(Reason::PartUnread)?.path;
    let item = head.item(at)?;
    if head.all.contains(&at.file) || head.exports.contains(&(at.file, item.name)) {
        return Ok(false);
    }
    let earlier = changed::change_of(view.sources(), path)
        .and_then(|file| file.old_path.as_deref())
        .unwrap_or(path);
    for base in old {
        let previous = base.previous(earlier, record, item)?;
        if (row == WIDE) != previous.is_none() {
            return Ok(false);
        }
        let before = previous
            .map(|id| base.item(id))
            .transpose()?
            .map_or(Visibility::Private, |it| it.visibility);
        if before >= item.visibility {
            return Ok(false);
        }
        let users = head.users(view, at, before)?;
        if users.is_empty() {
            continue;
        }
        let Some(previous) = previous else {
            return Ok(false);
        };
        let existing = base.users(view, previous, before)?;
        if !users.is_subset(&existing) {
            return Ok(false);
        }
    }
    if head.uncertain.contains(&item.name) || head.uses.declarations(item.name).len() > 1 {
        return Err(Reason::UnclearLink);
    }
    Ok(true)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let head = Side::read(view, view.head())?;
    let old = view
        .bases()?
        .iter()
        .map(|base| Side::read(view, base))
        .collect::<Result<Vec<_>, _>>()?;
    for row in ROWS {
        if out.is_due(row) {
            compare(view, out, row, &head, &old)?;
        }
    }
    Ok(())
}

fn compare<'a>(
    view: &View<'a>,
    out: &mut Answers<'_>,
    row: MeasureId,
    head: &Side<'a>,
    old: &[Side<'a>],
) -> Result<(), Reason> {
    out.looked(row, 0);
    for record in head.project.records() {
        view.work().draw(1)?;
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if !out.reads(row, record.language) || file.class != PathClass::Product {
            continue;
        }
        out.looked(row, 1);
        // At least one base has exactly these same declarations.
        if !changed::is_changed(file) {
            continue;
        }
        let mut tests = HashSet::new();
        for function in &record.functions {
            view.work().draw(1)?;
            if function.flags.has(FunctionFlags::TEST) {
                tests.insert(function.item);
            }
        }
        for (index, item) in (0..).zip(&record.items) {
            view.work().draw(1)?;
            let name = head.project.name(item.name);
            if item.is_local
                || item.visibility == Visibility::Private
                || tests.contains(&index)
                || matches!(name, "main" | "init" | "__main__")
                || item.kind == ItemKind::Module
                || (record.language == SourceLanguage::Go && item.visibility == Visibility::Package)
                || (row == WIDE
                    && item.visibility == Visibility::Public
                    && (root(&file.path, record.language) || head.roots.contains(&*file.path)))
            {
                continue;
            }
            let at = RowRef {
                file: record.file,
                row: index,
            };
            let place = Place::lines(&file.path, item.lines).named(name);
            match unnecessary(view, head, old, row, at) {
                Ok(true) => {
                    let text = if row == WIDE {
                        "no use outside this module needs this export"
                    } else {
                        "no new outside user needs the wider access"
                    };
                    let mut finding = Finding::new(place, text);
                    finding.at_base = vec![BaseMatch::NotThere; old.len()];
                    out.finding(row, finding);
                }
                Ok(false) => {}
                Err(Reason::UnclearLink) => out.unknown(row, place.gap(Reason::UnclearLink)),
                Err(reason) => return Err(reason),
            }
        }
    }
    // NameUses includes calls with an unknown receiver among the possible
    // users of each matching declaration. Unresolved named imports were
    // checked separately. No unrelated call can supply another spelling.
    if view.list_gaps().next().is_none()
        && view.unread_files().is_empty()
        && view.sources().modules.is_empty()
        && head.complete
        && old.iter().all(|side| side.complete)
    {
        out.weighed(row);
    }
    Ok(())
}

fn library_roots<'a>(view: &View<'_>, project: &'a Project) -> Result<HashSet<&'a Path>, Reason> {
    let work = view.work();
    let mut roots = HashSet::new();
    for package in &project.settings().packages {
        work.draw(1)?;
        for entry in &package.entries {
            work.draw(1)?;
            if entry.kind == EntryKind::Library {
                roots.insert(entry.path.as_path());
            }
        }
    }
    Ok(roots)
}

struct Imported<'a> {
    hands_on: bool,
    names: &'a [ImportName],
}

/// A Rust module declaration creates a module. Only an import of its
/// contents can make the items inside available by another path.
fn imported(project: &Project, from: FileId, row: u32) -> Result<Option<Imported<'_>>, Reason> {
    let record = project.record(from).ok_or(Reason::PartUnread)?;
    let import = record.imports.get(row as usize).ok_or(Reason::PartUnread)?;
    Ok((import.form != ImportForm::Module).then(|| Imported {
        hands_on: import.hands_on,
        names: import.names.of(&record.import_names),
    }))
}
