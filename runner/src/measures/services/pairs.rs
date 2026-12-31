//! Only compare a directed pair with the same two names at each revision.
use super::{Answers, MeasureId, Model, Read, Reason, SideSet, View, Work};
use crate::engine::answer::{BaseValue, Place, Rests, Sides, Value};
use std::collections::BTreeMap;

pub(super) struct Reading {
    pub(super) place: Place,
    /// An absent pair has no recorded occurrences of an event. Amounts
    /// and ratios have no comparable base when the pair did not exist.
    pub(super) absent_is_zero: bool,
    pub(super) result: Read<Value>,
    pub(super) note: Option<&'static str>,
}

pub(super) type Pairs = BTreeMap<(String, String), Reading>;

/// A missing destination may be any otherwise unmatched target of the
/// same entry. Ordinary service names and labels are never empty.
pub(super) fn unknown_target(pairs: &mut Pairs, entry: &str, place: Place) {
    pairs.insert(
        (entry.to_owned(), String::new()),
        Reading {
            place,
            absent_is_zero: false,
            result: Err(Reason::UnknownForm),
            note: None,
        },
    );
}

/// Bound retained pair records across revisions. Budget about 32 MiB for labels, values and
/// report entries together, allowing 1 KiB per pair of bounded service names.
/// All revisions of the row draw from the same allowance.
pub(super) struct Capacity(usize);

impl Capacity {
    pub(super) fn new() -> Self {
        Self(32 * 1024)
    }
    pub(super) fn take(&mut self) -> Read<()> {
        self.0 = self.0.checked_sub(1).ok_or(Reason::TooLarge)?;
        Ok(())
    }
}

pub(super) fn answer(
    view: &View<'_>,
    out: &mut Answers<'_>,
    row: MeasureId,
    measure: impl Fn(&Model, &Work, &mut Capacity) -> Read<Pairs>,
) -> Read<()> {
    let head = Model::read(view, out, row, SideSet::HEAD)?;
    let mut capacity = Capacity::new();
    let now = measure(&head, view.work(), &mut capacity)?;
    let mut bases = Vec::new();
    for (i, d) in view.base_declared()?.iter().enumerate() {
        if d.services.is_empty() {
            bases.push(Pairs::new());
            continue;
        }
        let old = Model::read(view, out, row, SideSet::base(i))?;
        bases.push(measure(&old, view.work(), &mut capacity)?);
    }
    out.looked(row, now.len() as u64);
    for (
        key,
        Reading {
            place,
            absent_is_zero,
            result,
            note,
        },
    ) in now
    {
        view.work().draw(1 + bases.len() as u64)?;
        let value = match result {
            Ok(value) => value,
            Err(reason) => {
                out.unresolved_item(row, place.gap(reason));
                continue;
            }
        };
        let mut sides = Sides::head(value);
        let unknown = (key.0.clone(), String::new());
        for older in &bases {
            sides.bases.push(
                match older
                    .get(&key)
                    .or_else(|| older.get(&unknown))
                    .map(|p| p.result)
                {
                    Some(Ok(previous)) => BaseValue::same(previous),
                    Some(Err(reason)) => BaseValue::Unknown(reason),
                    None if absent_is_zero => BaseValue::same(Value::count(0)),
                    None => BaseValue::Absent,
                },
            );
        }
        if let Some(text) = note {
            out.explain(row, &place, text.to_owned());
        }
        out.value(row, place, sides, Rests::OnPlace);
    }
    Ok(())
}
