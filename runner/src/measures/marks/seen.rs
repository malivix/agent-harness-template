//! The `Seen` type, and what of it is new.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::sync::Arc;

use super::super::changed::{Pool, change_of, changed, moves};
use super::super::{Answers, MeasureId, UnitName, View};
use super::stubs;
use crate::engine::answer::{BaseMatch, Finding, LineRange, Place, Reason, Sides, Value};
use crate::engine::facts::{FileRecord, NameId};

/// Something that a row found in one version of a file.
#[derive(Clone, Copy, Debug)]
pub(in crate::measures) struct Seen {
    /// The place of its row in the list of the unit.
    pub(in crate::measures) row: u16,
    pub(in crate::measures) line: u32,
    /// Two with the same name are the same thing, wherever they stand.
    pub(in crate::measures) name: NameId,
    /// What it is when its words can change without a new thing: a mark of open work that somebody
    /// words better.
    pub(in crate::measures) kind: Option<&'static str>,
}

/// Its file, its row, its name and whether each merge base has a partner.
type Group<'a> = (&'a Arc<Path>, u16, NameId, Vec<bool>);

/// Makes the text of a finding.
type Words<'a> = dyn Fn(&Seen) -> String + 'a;

/// What `unit` noted for the row at `row` or, without one, for all rows.
pub(in crate::measures) fn noted(unit: UnitName, record: &FileRecord) -> Vec<Seen> {
    let seen = record.notes_of(unit).iter().filter_map(|note| {
        Some(Seen {
            row: note.kind,
            line: note.line,
            name: note.name?,
            kind: None,
        })
    });
    seen.collect()
}

/// What the changed files had at one merge base.
struct Before<'a> {
    names: Pool<(u16, NameId)>,
    /// The words of those with a kind, by the path of now.
    kinds: BTreeMap<(&'a Arc<Path>, &'static str), Vec<NameId>>,
}

impl Default for Before<'_> {
    fn default() -> Self {
        Self {
            names: Pool::new(),
            kinds: BTreeMap::new(),
        }
    }
}

impl<'a> Before<'a> {
    /// Takes the partner of `one` with the same words.
    fn take(&mut self, path: &'a Arc<Path>, one: &Seen) -> bool {
        let is_there = self.names.take(&(one.row, one.name)) == BaseMatch::There;
        if is_there {
            self.take_kind(path, one, |old| old == one.name);
        }
        is_there
    }

    /// How many of the same kind are left in the same file.
    fn of_kind(&self, path: &'a Arc<Path>, one: &Seen) -> usize {
        let kind = one.kind.and_then(|kind| self.kinds.get(&(path, kind)));
        kind.map_or(0, Vec::len)
    }

    /// Takes the first one of the same kind in the same file for which `is_same` holds.
    fn take_kind(
        &mut self,
        path: &'a Arc<Path>,
        one: &Seen,
        is_same: impl Fn(NameId) -> bool,
    ) -> bool {
        let kind = one.kind.and_then(|kind| self.kinds.get_mut(&(path, kind)));
        kind.is_some_and(|all| {
            let place = all.iter().position(|old| is_same(*old));
            place.map(|place| all.swap_remove(place)).is_some()
        })
    }
}

/// Reports what `seen` finds in the changed files of the head. What a merge base had anywhere in
/// the changed files is old, so code that only moved is not new.
pub(in crate::measures) fn report(
    view: &View<'_>,
    rows: &[MeasureId],
    seen: &dyn Fn(&FileRecord) -> Vec<Seen>,
    words: &Words<'_>,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    let mut pools = Vec::new();
    let moved: HashMap<&Path, &Arc<Path>> = moves(view.sources()).collect();
    for base in view.bases()? {
        let mut pool = Before::default();
        for (file, record) in changed(view, base) {
            let own = seen(record);
            view.work().draw(own.len() as u64)?;
            let path = moved.get(&*file.path).copied().unwrap_or(&file.path);
            for one in own {
                pool.names.add((one.row, one.name));
                if let Some(kind) = one.kind {
                    pool.kinds.entry((path, kind)).or_default().push(one.name);
                }
            }
        }
        pools.push(pool);
    }
    let mut here: Vec<(bool, &Arc<Path>, Seen)> = Vec::new();
    for (file, record) in changed(view, view.head()) {
        let change = change_of(view.sources(), &file.path);
        let own = seen(record);
        view.work().draw(own.len() as u64)?;
        here.extend(own.into_iter().map(|one| {
            let line = LineRange::one(one.line);
            let is_added = change.is_none_or(|change| change.touches(line));
            (is_added, &file.path, one)
        }));
    }
    // A line that the change left alone takes its partner before a new one can.
    here.sort_by_key(|(is_added, ..)| *is_added);
    // The same thing in one file is one finding with its number of places.
    let mut groups: BTreeMap<Group<'_>, (Seen, u64)> = BTreeMap::new();
    let mut found: Vec<Vec<bool>> = Vec::new();
    for (_, path, one) in &here {
        let old = pools.iter_mut().map(|pool| pool.take(path, one));
        found.push(old.collect());
    }
    for ((_, path, one), mut old) in here.into_iter().zip(found) {
        for (is_old, pool) in old.iter_mut().zip(&mut pools) {
            // All that kept their words have taken their place now.
            if *is_old {
                continue;
            }
            view.work().draw(pool.of_kind(path, &one) as u64)?;
            let name = |own| view.head().name(own);
            let is_same = |was| stubs::is_reworded(name(was), name(one.name));
            *is_old = pool.take_kind(path, &one, is_same);
        }
        let key = (path, one.row, one.name, old);
        let group = groups.entry(key).or_insert((one, 0));
        group.0.line = group.0.line.min(one.line);
        group.1 += 1;
    }
    for ((path, row, _, old), (one, count)) in groups {
        let Some(&row) = rows.get(usize::from(row)) else {
            continue;
        };
        let mut text = words(&one);
        if count > 1 {
            text = format!("{text}, {count} times");
        }
        let mut finding = Finding::new(Place::lines(path, LineRange::one(one.line)), text);
        finding.sides = Sides::head(Value::count(count));
        finding.at_base = old.into_iter().map(BaseMatch::from).collect();
        out.finding(row, finding);
    }
    Ok(())
}

/// Counts the changed files of the head in which `reads` lets a row look.
pub(in crate::measures) fn looked(
    view: &View<'_>,
    rows: &[MeasureId],
    reads: fn(MeasureId, &FileRecord) -> bool,
    out: &mut Answers<'_>,
) {
    for &row in rows {
        let files = changed(view, view.head()).filter(|(_, record)| reads(row, record));
        out.looked(row, files.count() as u64);
    }
}
