//! Only compare a directed pair with the same two names at each revision.
use super::{Answers, MeasureId, Model, Read, Reason, SideSet, View, Work};
use crate::engine::answer::{BaseValue, Place, Rests, Sides, Value};
use std::collections::BTreeMap;

pub(super) struct Reading {
    pub(super) place: Place,
    pub(super) result: Read<Value>,
    pub(super) note: Option<&'static str>,
}

pub(super) type Pairs = BTreeMap<(String, String), Reading>;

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
    measure: fn(&Model, &Work, &mut Capacity) -> Read<Pairs>,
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
        for older in &bases {
            sides.bases.push(match older.get(&key).map(|p| p.result) {
                Some(Ok(previous)) => BaseValue::same(previous),
                Some(Err(reason)) => BaseValue::Unknown(reason),
                None => BaseValue::Absent,
            });
        }
        if let Some(text) = note {
            out.explain(row, &place, text.to_owned());
        }
        out.value(row, place, sides, Rests::OnPlace);
    }
    Ok(())
}
