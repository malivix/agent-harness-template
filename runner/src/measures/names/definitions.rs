//! Text a reader needs outside a function. Stop after the first level.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::Arc;

use crate::engine::answer::{BaseValue, Bound, PairKind, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{
    Access, FileRecord, FileText, FunctionFlags, ItemKind, Link, NameId, NodeKind, RowRef,
    SourceFile, TokenKind,
};
use crate::engine::{Notes, Project, Work};
use crate::measures::shape::functions::{self, Old};
use crate::measures::{Answers, MeasureId, UnitName, View};

pub(super) const ROW: MeasureId = MeasureId("definitions-to-open");
const LENGTH: u16 = 0;
const WRITE: u16 = 1;

/// Keep the declaration length by item number before the tree is dropped.
/// Overlapping types and methods share the same prefix sums.
pub(super) fn note(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let mut counts = Vec::with_capacity(file.tokens.kind.len() + 1);
    let mut written = 0_i64;
    counts.push(written);
    for kind in &file.tokens.kind {
        if !matches!(
            kind,
            TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent | TokenKind::End
        ) {
            written += 1;
        }
        counts.push(written);
    }
    for (row, item) in (0..).zip(&file.tree.items) {
        let span = if item.kind == ItemKind::Type {
            item.span
        } else {
            item.signature
        };
        let start = counts.get(span.first as usize).ok_or(Reason::UnknownForm)?;
        let end = counts
            .get(span.last as usize + 1)
            .ok_or(Reason::UnknownForm)?;
        let tokens = end
            .checked_sub(*start)
            .filter(|n| *n >= 0)
            .ok_or(Reason::UnknownForm)?;
        notes.add(LENGTH, row, None, tokens)?;
    }
    writes(file, notes)
}

struct Scope {
    last: u32,
    item: Option<u32>,
    // A name stays local through the end of its outermost declaration.
    local: HashMap<u32, u32>,
}

fn writes(file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let functions: HashMap<_, _> = file.tree.functions.iter().map(|f| (f.node.0, f)).collect();
    let name = |token: u32| {
        file.tokens
            .value
            .get(token as usize)
            .copied()
            .ok_or(Reason::UnknownForm)
    };
    let mut stack: Vec<Scope> = Vec::new();
    let mut blocks = Vec::new();
    for (index, node) in (0_u32..).zip(&file.tree.nodes) {
        while stack.last().is_some_and(|scope| scope.last < index) {
            stack.pop();
        }
        while blocks.last().is_some_and(|&last| last < index) {
            blocks.pop();
        }
        let last = index.checked_add(node.size).ok_or(Reason::UnknownForm)?;
        if let Some(f) = functions.get(&index) {
            let mut local = HashMap::new();
            for param in f.parameters.of(&file.tree.parameters) {
                if let Some(token) = param.name {
                    local.insert(name(token)?, last);
                }
            }
            stack.push(Scope {
                last,
                item: Some(f.item),
                local,
            });
        }
        let Some(scope) = stack.last_mut() else {
            continue;
        };
        if node.kind == NodeKind::Block {
            blocks.push(last);
        } else if node.kind == NodeKind::Define {
            let end = blocks.last().copied().unwrap_or(scope.last);
            let until = scope.local.entry(name(node.token)?).or_default();
            *until = (*until).max(end);
        } else if node.kind == NodeKind::Assign
            && scope
                .local
                .get(&name(node.token)?)
                .is_none_or(|&end| end < index)
            && let Some(row) = scope.item.take()
        {
            notes.add(WRITE, row, None, 1)?;
        }
    }
    Ok(())
}

#[derive(Default)]
struct Cost {
    signature: u64,
    body: Option<u64>,
}

#[derive(Default)]
struct Reading {
    names: BTreeMap<RowRef, bool>,
    doubtful: HashSet<NameId>,
}

#[derive(Default)]
struct Index {
    unread: bool,
    costs: HashMap<RowRef, Cost>,
    readers: HashMap<RowRef, Reading>,
}

impl Index {
    fn build(project: &Project, work: &Work) -> Result<Self, Reason> {
        let mut index = Self::default();
        for record in project.records() {
            work.draw(1)?;
            index.unread |= !record.gaps.is_empty();
            index.price(record, work)?;
            index.readers(project, record, work)?;
        }
        // Each unresolved receiver belongs to one group, even when a
        // thousand types declare a method with that same name.
        let shared = project.uses(work)?.shared_users();
        for group in 0..shared.len() {
            work.draw(1)?;
            for &user in shared.of(group) {
                work.draw(1)?;
                if !user.is_top() {
                    index
                        .readers
                        .entry(user)
                        .or_default()
                        .doubtful
                        .insert(NameId::new(group));
                }
            }
        }
        index.missing_imports(project, work)?;
        Ok(index)
    }

    fn missing_imports(&mut self, project: &Project, work: &Work) -> Result<(), Reason> {
        let mut missing = HashMap::new();
        for edge in &project.imports(work)?.unresolved {
            work.draw(1)?;
            let record = project.record(edge.from).ok_or(Reason::PartUnread)?;
            let import = record
                .imports
                .get(edge.import as usize)
                .ok_or(Reason::PartUnread)?;
            let names = missing.entry(edge.from).or_insert_with(HashSet::new);
            names.extend(import.here);
            names.insert(import.path);
            let brought = import.names.of(&record.import_names);
            work.draw(brought.len() as u64)?;
            names.extend(brought.iter().map(|name| name.here));
        }
        for record in project.records() {
            work.draw(1)?;
            let Some(names) = missing.get(&record.file) else {
                continue;
            };
            for usage in &record.name_uses {
                work.draw(1)?;
                if let Some(row) = usage.function()
                    && names.contains(&usage.name())
                {
                    let user = RowRef {
                        file: record.file,
                        row: row.row(),
                    };
                    self.readers
                        .entry(user)
                        .or_default()
                        .doubtful
                        .insert(usage.name());
                }
            }
        }
        Ok(())
    }

    fn readers(
        &mut self,
        project: &Project,
        record: &FileRecord,
        work: &Work,
    ) -> Result<(), Reason> {
        let uses = project.uses(work)?;
        let calls = project.links(work)?;
        let file = record.file;
        for (row, item) in (0..).zip(&record.items) {
            work.draw(1)?;
            let target = RowRef { file, row };
            let Some((certain, possible)) = uses.direct_users(target) else {
                continue;
            };
            work.draw((certain.len() + possible.len()) as u64)?;
            for &reader in certain.iter().filter(|own| !own.is_top()) {
                self.readers
                    .entry(reader)
                    .or_default()
                    .names
                    .entry(target)
                    .or_insert(false);
            }
            for &reader in possible.iter().filter(|own| !own.is_top()) {
                self.readers
                    .entry(reader)
                    .or_default()
                    .doubtful
                    .insert(item.name);
            }
        }
        for (row, _) in (0..).zip(&record.functions) {
            work.draw(1)?;
            let reader = RowRef { file, row };
            for &call in calls.calls_of(reader) {
                work.draw(1)?;
                if let Link::Certain(target) = calls.target(RowRef { file, row: call }) {
                    self.readers
                        .entry(reader)
                        .or_default()
                        .names
                        .insert(target, true);
                }
            }
        }
        Ok(())
    }

    fn price(&mut self, record: &FileRecord, work: &Work) -> Result<(), Reason> {
        let mut writes = HashSet::new();
        for entry in record.notes_of(UnitName("names")) {
            work.draw(1)?;
            let target = RowRef {
                file: record.file,
                row: entry.line,
            };
            if entry.kind == WRITE {
                writes.insert(entry.line);
            }
            if entry.kind == LENGTH {
                self.costs.entry(target).or_default().signature =
                    u64::try_from(entry.value).map_err(|_negative| Reason::UnknownForm)?;
            }
        }
        for field in &record.field_uses {
            work.draw(1)?;
            if field.access != Access::Read
                && let Some(row) = field.function
                && let Some(f) = record.functions.get(row.index())
            {
                writes.insert(f.item);
            }
        }
        for f in &record.functions {
            work.draw(1)?;
            if writes.contains(&f.item) || f.counts.error_exits > 0 {
                let target = RowRef {
                    file: record.file,
                    row: f.item,
                };
                self.costs.entry(target).or_default().body = Some(u64::from(f.counts.tokens));
            }
        }
        Ok(())
    }
}

struct Side<'a> {
    project: &'a Project,
    index: Index,
}

struct Total {
    value: Value,
    possible: usize,
    certain: usize,
}

impl<'a> Side<'a> {
    fn new(project: &'a Project, work: &Work) -> Result<Self, Reason> {
        Ok(Self {
            project,
            index: Index::build(project, work)?,
        })
    }

    fn count(&self, at: RowRef, work: &Work) -> Result<Total, Reason> {
        let own = self
            .project
            .record(at.file)
            .and_then(|record| record.functions.get(at.row as usize))
            .ok_or(Reason::PartUnread)?;
        let mut tokens = u64::from(own.counts.tokens);
        let mut certain = 0;
        let mut possible = 0;
        if let Some(reading) = self.index.readers.get(&at) {
            let mut doubtful = reading.doubtful.clone();
            for (&target, &called) in &reading.names {
                work.draw(1)?;
                let item = self
                    .project
                    .record(target.file)
                    .and_then(|record| record.items.get(target.row as usize))
                    .ok_or(Reason::PartUnread)?;
                doubtful.remove(&item.name);
                if target.file == at.file && target.row == own.item {
                    continue;
                }
                let cost = self.index.costs.get(&target).ok_or(Reason::PartUnread)?;
                let full = cost.body.filter(|_| called);
                tokens += full.unwrap_or(cost.signature);
                certain += 1;
            }
            possible = doubtful.len();
        }
        let mut value = Value::count(tokens);
        if possible > 0 {
            value.bound = Bound::AtLeast;
        }
        Ok(Total {
            value,
            possible,
            certain,
        })
    }

    fn before(
        &self,
        work: &Work,
        base: usize,
        at: RowRef,
        file: &SourceFile,
    ) -> Result<BaseValue, Reason> {
        Ok(match functions::old(self.project, base, at, file) {
            Old::At(old, pair) => {
                let value = self.count(old, work)?.value;
                let source = self
                    .project
                    .sources()
                    .file(old.file)
                    .ok_or(Reason::PartUnread)?;
                let path = (file.path != source.path).then(|| Arc::clone(&source.path));
                BaseValue::Known { value, pair, path }
            }
            Old::Absent => BaseValue::Absent,
            Old::Unknown => BaseValue::Unknown(Reason::UnclearLink),
        })
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let work = view.work();
    let head = Side::new(view.head(), work)?;
    let bases = functions::bases(view)?
        .iter()
        .map(|base| Side::new(base, work))
        .collect::<Result<Vec<_>, _>>()?;
    // When all source was read, the index already accounts for uncertain
    // names one reader at a time. An unread file can hide other dependencies.
    let complete = |side: &Side<'_>| !side.index.unread && side.project.settings().gaps.is_empty();
    let rests = if view.list_gaps().next().is_none()
        && view.unread_files().is_empty()
        && view.sources().modules.is_empty()
        && complete(&head)
        && bases.iter().all(complete)
    {
        Rests::OnPlace
    } else {
        Rests::OnScope
    };
    let mut population = Vec::new();
    let mut upper = Vec::new();

    view.change()?;
    out.looked(ROW, 0);
    for record in head.project.records() {
        work.draw(1)?;
        let file = view.sources().file(record.file).ok_or(Reason::PartUnread)?;
        if !file.class.may_get_finding() || !out.reads(ROW, record.language) {
            continue;
        }
        for (row, own) in (0..).zip(&record.functions) {
            work.draw(1)?;
            if own.flags.has(FunctionFlags::NO_BODY) {
                continue;
            }
            out.looked(ROW, 1);
            let at = RowRef {
                file: record.file,
                row,
            };
            let now = head.count(at, work)?;
            let number = now.value.amount.as_number().ok_or(Reason::Undefined)?;
            let certain = now.value.bound == Bound::Exact;

            upper.push(if certain { number } else { f64::INFINITY });
            let previous = bases
                .iter()
                .enumerate()
                .map(|(i, base)| base.before(work, i, at, file))
                .collect::<Result<Vec<_>, _>>()?;
            let unchanged = previous.iter().all(|entry| matches!(entry, BaseValue::Known {value, pair: PairKind::Same, ..} if *value == now.value));
            let changed = crate::measures::changed::change_of(view.sources(), &file.path)
                .is_some_and(|change| change.touches(own.lines));
            if unchanged && !changed {
                population.push(number);
                continue;
            }
            let name = head.project.name(own.name);
            let place = Place::lines(&file.path, own.lines).named(name);
            if now.possible > 0 {
                let text = format!(
                    "{} of {} names have no certain definition",
                    now.possible,
                    now.possible + now.certain
                );
                out.explain(ROW, &place, text);
            }
            out.value(
                ROW,
                place,
                Sides {
                    head: now.value,
                    bases: previous,
                },
                rests,
            );
        }
    }
    out.population(ROW, population);
    out.upper_population(ROW, upper);
    Ok(())
}
