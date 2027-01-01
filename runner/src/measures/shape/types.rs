//! One pass over the types of both sides, for the rows about a type.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use super::{NAME, formulas, functions, passes};
use crate::engine::Project;
use crate::engine::answer::{
    Amount, BaseValue, Bound, LineRange, PairKind, Place, Reason, Rests, Sides, Value,
};
use crate::engine::facts::{
    FileRecord, FunctionFlags, Item, ItemKind, NameId, RowRef, SideSet, SourceFile, SourceLanguage,
    TypeForm,
};
use crate::measures::changed::moves;
use crate::measures::{Answers, MeasureId, View, size};

/// What a row counts of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::measures) enum Part {
    /// The sum of `v(G)` over its methods, without tests.
    Methods,
    /// The weight of the largest type of a field.
    WrittenTypes,
}

/// A type on one side.
#[derive(Debug, Default)]
struct Own {
    /// `None` when it has no method or no written type.
    count: Option<u64>,
    place: Option<(Arc<Path>, LineRange)>,
    /// A part of it was not read.
    is_part: bool,
}

/// A type: the number of its scope, the name around it and its own.
type Key = (u32, Option<NameId>, NameId);

/// Answers `row` with one part of each type.
pub(in crate::measures) fn answer(
    view: &View<'_>,
    row: MeasureId,
    part: Part,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    if !out.is_due(row) {
        return Ok(());
    }
    let projects = functions::bases(view)?;
    let scopes = Scopes::new(view, projects.len());
    let head = Side::new(view, &scopes, (view.head(), SideSet::HEAD), part)?;
    let bases = (0..).zip(projects);
    let bases = bases.map(|(at, base)| Side::new(view, &scopes, (base, SideSet::base(at)), part));
    let bases = bases.collect::<Result<Vec<_>, _>>()?;
    let gone: Vec<_> = bases.iter().map(|base| base.gone(&head)).collect();
    let mut others = Vec::new();
    let mut seen = 0;
    for (key, own) in &head.types {
        let (Some(now), Some((path, lines))) = (own.value(), &own.place) else {
            continue;
        };
        seen += 1;
        if !scopes.changed.contains(&key.0) {
            others.extend(now.amount.as_number());
            continue;
        }
        let old = bases.iter().zip(&gone);
        let old: Vec<BaseValue> = old
            .map(|(base, missing)| base.value(key, missing, path))
            .collect();
        if functions::is_unchanged(&old, now) {
            others.extend(now.amount.as_number());
            continue;
        }
        let place = Place::lines(path, *lines).named(view.head().name(key.2));
        let sides = Sides {
            head: now,
            bases: old,
        };
        out.value(row, place, sides, Rests::OnPlace);
    }
    out.looked(row, seen);
    out.population(row, others);
    Ok(())
}

impl Own {
    fn value(&self) -> Option<Value> {
        let bound = if self.is_part {
            Bound::AtLeast
        } else {
            Bound::Exact
        };
        self.count.map(|count| Value {
            amount: Amount::Count(count),
            bound,
        })
    }
}

/// Where the methods of a type stand: its file, and in Go every file of its folder. A renamed file
/// has the scope of its new path.
pub(in crate::measures) struct Scopes<'a> {
    renames: HashMap<&'a Path, &'a Path>,
    numbers: HashMap<&'a Path, u32>,
    /// The scopes with a file that is not the same on all sides.
    changed: HashSet<u32>,
}

impl<'a> Scopes<'a> {
    pub(in crate::measures) fn new(view: &View<'a>, bases: usize) -> Self {
        let set = view.sources();
        let mut found = Self {
            renames: moves(set).map(|(old, now)| (old, &**now)).collect(),
            numbers: HashMap::new(),
            changed: HashSet::new(),
        };
        for file in &set.files {
            let next = u32::try_from(found.numbers.len()).unwrap_or(u32::MAX);
            let Some(path) = found.path(file) else {
                continue;
            };
            let number = *found.numbers.entry(path).or_insert(next);
            let is_old = (0..bases).all(|at| file.side.has(SideSet::base(at)));
            if !is_old || !file.side.has(SideSet::HEAD) {
                found.changed.insert(number);
            }
        }
        found
    }

    fn path(&self, file: &'a SourceFile) -> Option<&'a Path> {
        let is_gone = !file.side.has(SideSet::HEAD);
        let new = self.renames.get(&*file.path).filter(|_| is_gone);
        let path = new.copied().unwrap_or(&file.path);
        Some(if file.language? == SourceLanguage::Go {
            path.parent().unwrap_or(path)
        } else {
            path
        })
    }

    pub(in crate::measures) fn number(&self, file: &'a SourceFile) -> Option<u32> {
        self.numbers.get(self.path(file)?).copied()
    }
}

/// The types of one side. Those of a base are only the ones of a changed scope.
struct Side {
    types: BTreeMap<Key, Own>,
    /// A changed file was not read in full, so a type that is missing can stand there.
    has_gap: bool,
}

impl Side {
    fn new<'a>(
        view: &View<'a>,
        scopes: &Scopes<'a>,
        (project, side): (&Project, SideSet),
        part: Part,
    ) -> Result<Self, Reason> {
        let mut found = Self {
            types: BTreeMap::new(),
            has_gap: false,
        };
        let mut open = HashSet::new();
        let passing = match part {
            Part::Methods => passes::noted(project, NAME),
            Part::WrittenTypes => HashMap::new(),
        };
        for (id, file) in view.sources().numbered() {
            let Some(scope) = scopes.number(file).filter(|_| file.side.has(side)) else {
                continue;
            };
            let is_needed = side == SideSet::HEAD || scopes.changed.contains(&scope);
            if !is_needed || !file.class.may_get_finding() {
                continue;
            }
            let record = project.record(id);
            if record.is_none_or(|record| !record.gaps.is_empty()) {
                open.insert(scope);
                found.has_gap |= !file.side.has(SideSet::HEAD);
            }
            let Some(record) = record else {
                continue;
            };
            view.work().draw(record.items.len() as u64)?;
            match part {
                Part::Methods => found.add_methods(&passing, record, file, scope),
                Part::WrittenTypes => found.add_written(project, record, file, scope),
            }
        }
        for (key, own) in &mut found.types {
            own.is_part = open.contains(&key.0);
        }
        Ok(found)
    }

    /// The largest written type of the fields. An alias stands for its type, so nobody who reads
    /// a field has to read more than its name.
    fn add_written(
        &mut self,
        project: &Project,
        record: &FileRecord,
        file: &SourceFile,
        scope: u32,
    ) {
        for own in record
            .types
            .iter()
            .filter(|own| own.form != TypeForm::Alias)
        {
            let Some(item) = record.items.get(own.item as usize) else {
                continue;
            };
            let members = own.members.of(&record.members).iter();
            let written = members.filter_map(|member| member.written);
            let weights = written.map(|text| size::weight(project.name(text), record.language));
            let found = self.at(record, item, file, scope);
            found.count = found.count.max(weights.max());
        }
    }

    fn add_methods(
        &mut self,
        passing: &HashMap<RowRef, u64>,
        record: &FileRecord,
        file: &SourceFile,
        scope: u32,
    ) {
        for (row, own) in (0..).zip(&record.functions) {
            let owner = own.owner.and_then(|owner| record.items.get(owner.index()));
            let Some(owner) = owner.filter(|item| item.kind == ItemKind::Type) else {
                continue;
            };
            if own.flags.has(FunctionFlags::NO_BODY) || own.flags.has(FunctionFlags::TEST) {
                continue;
            }
            let place = RowRef {
                file: record.file,
                row,
            };
            let passing = passing.get(&place).copied().unwrap_or(0);
            let ways = formulas::ways(&own.counts, passing);
            let found = self.at(record, owner, file, scope);
            found.count = Some(found.count.unwrap_or(0).saturating_add(ways));
        }
    }

    /// The type of `item`. It stands where it was first seen.
    fn at(&mut self, record: &FileRecord, item: &Item, file: &SourceFile, scope: u32) -> &mut Own {
        let around = item.owner.and_then(|owner| record.items.get(owner.index()));
        let key = (scope, around.map(|around| around.name), item.name);
        let found = self.types.entry(key).or_default();
        found
            .place
            .get_or_insert_with(|| (Arc::clone(&file.path), item.lines));
        found
    }

    /// The types that are not in `head`, by name. `None` when there are several with it: a type
    /// that was moved can be any of them.
    fn gone(&self, head: &Self) -> HashMap<NameId, Option<&Own>> {
        let mut gone = HashMap::new();
        for (key, own) in &self.types {
            if !head.types.contains_key(key) {
                gone.entry(key.2)
                    .and_modify(|only| *only = None)
                    .or_insert(Some(own));
            }
        }
        gone
    }

    /// The value of the type at `key`, which stands in the file `now` today.
    fn value(&self, key: &Key, gone: &HashMap<NameId, Option<&Own>>, now: &Arc<Path>) -> BaseValue {
        let (old, pair) = match (self.types.get(key), gone.get(&key.2)) {
            (Some(old), _) => (old, PairKind::Same),
            (None, Some(Some(old))) => (*old, PairKind::Moved),
            (None, Some(None)) => return BaseValue::Unknown(Reason::UnclearLink),
            (None, None) if self.has_gap => return BaseValue::Unknown(Reason::PartUnread),
            (None, None) => return BaseValue::Absent,
        };
        let path = old.place.as_ref().map(|(path, _)| path);
        old.value()
            .map_or(BaseValue::Absent, |value| BaseValue::Known {
                value,
                pair,
                path: path.filter(|path| *path != now).cloned(),
            })
    }
}
