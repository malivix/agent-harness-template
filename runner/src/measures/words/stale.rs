//! The row `stale-comment`: the comment of a function still speaks of a parameter or of a name
//! that the change took away.

use std::collections::{BTreeMap, HashSet};

use super::super::changed::{change_of, changed};
use super::super::{Answers, View};
use super::{CODE, NAME, PARAMETER, STALE};
use crate::engine::Project;
use crate::engine::answer::{BaseMatch, Finding, LineRange, PairKind, Place, Reason};
use crate::engine::facts::{
    FileId, FileRecord, Function, FunctionFlags, NameId, NameUse, Note, ParameterKind, RowId,
    RowRef,
};

/// One name in the comment of a function.
type Mention<'a> = (RowRef, &'a Note, NameId);

/// Compares each function of the head with the one that it was at each merge base.
pub(super) fn run(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    if !out.is_due(STALE) {
        return Ok(());
    }
    let bases = view.bases()?;
    let head = view.head();
    let mut found: BTreeMap<(RowRef, u32, NameId), Vec<BaseMatch>> = BTreeMap::new();
    let items: HashSet<(FileId, NameId)> = changed(view, head)
        .flat_map(|(_, record)| record.items.iter().map(|item| (record.file, item.name)))
        .collect();
    for (at, base) in bases.iter().enumerate() {
        let pairs = base.pairs().iter();
        let pairs: BTreeMap<RowRef, (RowRef, PairKind)> = pairs
            .filter_map(|pair| Some((pair.head?, (pair.base?, pair.kind))))
            .collect();
        let gone = gone(base);
        for (row, note, name) in mentions(view) {
            let Some(new) = Side::of(head, row) else {
                continue;
            };
            let partner = pairs.get(&row);
            let old = partner.and_then(|&(partner, _)| Side::of(base, partner));
            let count = old.as_ref().map_or(0, |old| old.function.parameters.len());
            view.work()
                .draw(u64::from(count + new.function.parameters.len()) + 1)?;
            let was_there = match &old {
                Some(old) => old.takes(name) || (note.kind == CODE && old.function.name == name),
                None => gone.contains(&name),
            };
            if !was_there
                || new.takes(name)
                || (note.kind == CODE
                    && (items.contains(&(row.file, name)) || new.uses(name, view)?))
            {
                continue;
            }
            // A pattern can take the name out of what is given, and without a sure partner nobody
            // knows whose comment it was.
            let is_sure = partner.is_some_and(|&(_, kind)| kind != PairKind::Guessed)
                && !new.takes_more()
                && !new.function.flags.has(FunctionFlags::UNREAD_PART);
            let state = if is_sure {
                BaseMatch::NotThere
            } else {
                let path = head.sources().file(row.file).map(|file| &file.path);
                let place = path.map(|path| Place::lines(path, LineRange::one(note.line)));
                BaseMatch::NotKnown(place.unwrap_or_default().gap(Reason::UnclearLink))
            };
            // Bases before this one had nothing to say about it.
            let states = found.entry((row, note.line, name)).or_default();
            states.resize(at, BaseMatch::There);
            states.push(state);
        }
    }
    for ((row, line, name), mut at_base) in found {
        let Some(file) = head.sources().file(row.file) else {
            continue;
        };
        at_base.resize(bases.len(), BaseMatch::There);
        let is_gone = at_base.iter().all(|own| *own == BaseMatch::NotThere);
        if is_gone {
            let place = Place::lines(&file.path, LineRange::one(line)).named(head.name(name));
            let mut finding = Finding::new(place, "the comment names what the function had");
            finding.at_base = at_base;
            out.finding(STALE, finding);
        } else {
            let gaps = at_base.into_iter().filter_map(|own| match own {
                BaseMatch::NotKnown(gap) => Some(gap),
                BaseMatch::There | BaseMatch::NotThere => None,
            });
            gaps.for_each(|gap| out.unknown(STALE, gap));
        }
    }
    Ok(())
}

/// The names in the comments of the changed files, on lines that the change left alone.
fn mentions<'a>(view: &View<'a>) -> Vec<Mention<'a>> {
    let mut all = Vec::new();
    for (file, record) in changed(view, view.head()) {
        let change = change_of(view.sources(), &file.path);
        let mut seen = HashSet::new();
        for note in record.notes_of(NAME) {
            let is_own = matches!(note.kind, PARAMETER | CODE);
            let line = LineRange::one(note.line);
            let (Some(name), Ok(row)) = (note.name, u32::try_from(note.value)) else {
                continue;
            };
            if is_own
                && change.is_some_and(|change| !change.touches(line))
                && seen.insert((row, note.line, name))
            {
                let function = RowRef {
                    file: record.file,
                    row,
                };
                all.push((function, note, name));
            }
        }
    }
    all
}

/// A function on one side.
struct Side<'a> {
    record: &'a FileRecord,
    row: u32,
    function: &'a Function,
}

impl<'a> Side<'a> {
    fn of(project: &'a Project, row: RowRef) -> Option<Self> {
        let record = project.record(row.file)?;
        Some(Self {
            record,
            row: row.row,
            function: record.functions.get(row.row as usize)?,
        })
    }

    fn takes(&self, name: NameId) -> bool {
        let own = self.function.parameters.of(&self.record.parameters);
        own.iter().any(|own| own.name == Some(name))
    }

    /// True when a parameter can stand for names that nobody wrote.
    fn takes_more(&self) -> bool {
        let own = self.function.parameters.of(&self.record.parameters);
        own.iter()
            .any(|own| own.name.is_none() || own.kind == ParameterKind::Rest)
    }

    /// True when the function, or one inside of it, has the name in its code or as a text.
    fn uses(&self, name: NameId, view: &View<'_>) -> Result<bool, Reason> {
        let own = (self.row..).zip(self.record.functions.iter().skip(self.row as usize));
        for (row, _) in own.take_while(|(_, inner)| inner.lines.first <= self.function.lines.last) {
            view.work().draw(1)?;
            let lists = [&self.record.name_uses, &self.record.text_uses];
            let mut found = lists.map(|uses| NameUse::find(uses, Some(RowId::new(row)), name));
            if found.iter_mut().any(|found| found.is_some()) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The names of the functions of a merge base that have no partner now, and of their parameters.
fn gone(base: &Project) -> HashSet<NameId> {
    let alone = base.pairs().iter().filter(|pair| pair.head.is_none());
    let sides = alone.filter_map(|pair| Side::of(base, pair.base?));
    let names = sides.flat_map(|own| {
        let parameters = own.function.parameters.of(&own.record.parameters);
        let names = parameters.iter().filter_map(|parameter| parameter.name);
        names.chain([own.function.name])
    });
    names.collect()
}
