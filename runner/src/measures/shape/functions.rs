//! One pass over the functions of the head that answers all rows about a function.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use super::passes;
use crate::engine::Project;
use crate::engine::answer::{BaseValue, PairKind, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{
    FileId, FileRecord, Function, FunctionFlags, RowRef, SideSet, SourceFile,
};
use crate::measures::{Answers, MeasureId, UnitName, View};

/// A function on one side.
#[derive(Clone, Copy, Debug)]
pub(in crate::measures) struct Own<'a> {
    pub(in crate::measures) project: &'a Project,
    pub(in crate::measures) record: &'a FileRecord,
    pub(in crate::measures) function: &'a Function,
    /// What the unit noted for the parts that only pass on an error.
    pub(in crate::measures) passing: u64,
}

/// The value of a function, or `None` where the row has nothing to measure.
pub(in crate::measures) type Formula = fn(&Own<'_>) -> Option<Value>;

/// Answers the due ones of `rows`. A function whose body and value are the same at each merge base
/// only counts for the rank among all functions.
pub(in crate::measures) fn answer(
    view: &View<'_>,
    unit: UnitName,
    rows: &[(MeasureId, Formula)],
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    let due = rows.iter().filter(|(row, _)| out.is_due(*row));
    let mut due: Vec<Due> = due.map(|&(row, formula)| Due::new(row, formula)).collect();
    if due.is_empty() {
        return Ok(());
    }
    let head = Side::new(view.head(), unit);
    let bases = bases(view)?.iter().map(|base| Side::new(base, unit));
    let bases: Vec<Side<'_>> = bases.collect();
    for record in head.project.records() {
        let Some(file) = view.sources().file(record.file) else {
            continue;
        };
        if !file.class.may_get_finding() {
            continue;
        }
        view.work().draw(record.functions.len() as u64)?;
        let is_old = (0..bases.len()).all(|at| file.side.has(SideSet::base(at)));
        for (row, _) in (0..).zip(&record.functions) {
            let at = RowRef {
                file: record.file,
                row,
            };
            let Some(own) = head.own(at) else {
                continue;
            };
            let before = if is_old {
                Vec::new()
            } else {
                before(view, &bases, at, file)
            };
            for one in &mut due {
                one.take(&own, &before, file, out);
            }
        }
    }
    for own in due {
        out.looked(own.row, own.seen);
        out.population(own.row, own.others);
    }
    Ok(())
}

/// One row while the functions go by.
struct Due {
    row: MeasureId,
    formula: Formula,
    seen: u64,
    /// The values of the functions that the change leaves as they are.
    others: Vec<f64>,
}

impl Due {
    fn new(row: MeasureId, formula: Formula) -> Self {
        Self {
            row,
            formula,
            seen: 0,
            others: Vec::new(),
        }
    }

    /// Takes the value of `own`. `before` is empty for a function of a file that did not change.
    fn take(
        &mut self,
        own: &Own<'_>,
        before: &[Before<'_>],
        file: &SourceFile,
        out: &mut Answers<'_>,
    ) {
        let Some(now) = (self.formula)(own) else {
            return;
        };
        self.seen += 1;
        if before.iter().all(|old| old.is_same(own, now, self.formula)) {
            self.others.extend(now.amount.as_number());
            return;
        }
        let sides = Sides {
            head: now,
            bases: before.iter().map(|old| old.value(self.formula)).collect(),
        };
        let name = own.project.name(own.function.name);
        let place = Place::lines(&file.path, own.function.lines).named(name);
        out.value(self.row, place, sides, Rests::OnPlace);
    }
}

/// The project at each merge base. Without one nobody knows what the change touches.
pub(in crate::measures) fn bases<'a>(view: &View<'a>) -> Result<&'a [Project], Reason> {
    let bases = view.bases()?;
    if bases.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    Ok(bases)
}

/// Build the same project index for both the current code and its bases.
pub(in crate::measures) fn index_sides<'a, T>(
    view: &View<'a>,
    build: impl Fn(&'a Project, &crate::engine::Work) -> Result<T, Reason>,
) -> Result<(T, Vec<T>), Reason> {
    let work = view.work();
    let head = build(view.head(), work)?;
    let old = bases(view)?
        .iter()
        .map(|base| build(base, work))
        .collect::<Result<Vec<_>, _>>()?;
    Ok((head, old))
}

/// The value is the same at each merge base.
pub(in crate::measures) fn is_unchanged(bases: &[BaseValue], now: Value) -> bool {
    let mut bases = bases.iter();
    bases.all(|base| matches!(base, BaseValue::Known { value, .. } if *value == now))
}

/// The functions of one side, with what the unit noted.
struct Side<'a> {
    project: &'a Project,
    passing: HashMap<RowRef, u64>,
}

impl<'a> Side<'a> {
    fn new(project: &'a Project, unit: UnitName) -> Self {
        Self {
            project,
            passing: passes::noted(project, unit),
        }
    }

    /// The function at `place`, when it has a body.
    fn own(&self, place: RowRef) -> Option<Own<'a>> {
        let record = self.project.record(place.file)?;
        let function = record.functions.get(place.row as usize)?;
        (!function.flags.has(FunctionFlags::NO_BODY)).then(|| Own {
            project: self.project,
            record,
            function,
            passing: self.passing.get(&place).copied().unwrap_or(0),
        })
    }
}

/// A function at one merge base.
enum Before<'a> {
    Known {
        own: Own<'a>,
        pair: PairKind,
        /// Where it stood, when that is another file.
        path: Option<Arc<Path>>,
    },
    Absent,
    Unknown,
}

impl Before<'_> {
    fn is_same(&self, now: &Own<'_>, value: Value, formula: Formula) -> bool {
        match self {
            Self::Known { own, pair, .. } => {
                *pair != PairKind::Guessed
                    && own.function.body == now.function.body
                    && formula(own) == Some(value)
            }
            Self::Absent | Self::Unknown => false,
        }
    }

    fn value(&self, formula: Formula) -> BaseValue {
        match self {
            Self::Known { own, pair, path } => match formula(own) {
                Some(value) => BaseValue::Known {
                    value,
                    pair: *pair,
                    path: path.clone(),
                },
                // It had nothing to measure, such as no written type.
                None => BaseValue::Absent,
            },
            Self::Absent => BaseValue::Absent,
            Self::Unknown => BaseValue::Unknown(Reason::PartUnread),
        }
    }
}

/// Where a function of the head stood at a merge base.
pub(in crate::measures) enum Old {
    At(RowRef, PairKind),
    Absent,
    Unknown,
}

/// The function of the head at `now`, at the merge base with this number.
pub(in crate::measures) fn old(base: &Project, at: usize, now: RowRef, file: &SourceFile) -> Old {
    if file.side.has(SideSet::base(at)) {
        return Old::At(now, PairKind::Same);
    }
    // The pairs stand in the order of the head, and those without one at the end.
    let pairs = base.pairs();
    let first = pairs.partition_point(|pair| pair.head.is_some_and(|head| head < now));
    match pairs.get(first).filter(|pair| pair.head == Some(now)) {
        Some(pair) => match pair.base {
            Some(old) => Old::At(old, pair.kind),
            None if pair.kind == PairKind::Same => Old::Absent,
            None => Old::Unknown,
        },
        None => Old::Unknown,
    }
}

/// Whether each merge base lacks the function of the head at `now`. When nobody can tell, it does not.
pub(in crate::measures) fn is_new(
    bases: &[Project],
    now: RowRef,
    file: &SourceFile,
) -> impl Iterator<Item = bool> {
    let bases = bases.iter().enumerate();
    bases.map(move |(at, base)| matches!(old(base, at, now, file), Old::Absent))
}

/// The function of the head at `now` at each merge base.
fn before<'a>(
    view: &View<'a>,
    bases: &[Side<'a>],
    now: RowRef,
    file: &SourceFile,
) -> Vec<Before<'a>> {
    let of_base = |(at, base): (usize, &Side<'a>)| {
        let known = |old: RowRef, pair| {
            // A method that had no body is new with one.
            let own = base.own(old);
            own.map_or(Before::Absent, |own| Before::Known {
                own,
                pair,
                path: other_path(view, old.file, file),
            })
        };
        match old(base.project, at, now, file) {
            Old::At(row, pair) => known(row, pair),
            Old::Absent => Before::Absent,
            Old::Unknown => Before::Unknown,
        }
    };
    bases.iter().enumerate().map(of_base).collect()
}

fn other_path(view: &View<'_>, old: FileId, now: &SourceFile) -> Option<Arc<Path>> {
    let old = view.sources().file(old)?;
    (old.path != now.path).then(|| Arc::clone(&old.path))
}
