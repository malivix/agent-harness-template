//! The `Seen` type, and what of it is new.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use super::super::changed::{Pool, change_of, changed};
use super::super::{Answers, MeasureId, UnitName, View};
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
        })
    });
    seen.collect()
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
    for base in view.bases()? {
        let mut pool = Pool::new();
        for (_, record) in changed(view, base) {
            let own = seen(record);
            view.work().draw(own.len() as u64)?;
            for one in own {
                pool.add((one.row, one.name));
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
    for (_, path, one) in here {
        let old = pools.iter_mut();
        let old = old.map(|pool| pool.take(&(one.row, one.name)) == BaseMatch::There);
        let key = (path, one.row, one.name, old.collect());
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
