//! Pair lock or report readings with the same path on every best base.
use super::{Answers, MeasureId, Reason, View};
use crate::engine::answer::{Amount, BaseValue, Gap, Place, Rests, Sides, Value};
use crate::engine::facts::{ChangeStatus, SideSet};
use crate::formats::Formats;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;
use std::sync::Arc;

pub(super) type Readings = BTreeMap<Arc<Path>, Result<[Amount; 2], Reason>>;

fn previous(base: &Readings, path: &Path, index: usize) -> BaseValue {
    match base.get(path) {
        None => BaseValue::Absent,
        Some(Err(why)) => BaseValue::Unknown(*why),
        Some(Ok(amounts)) => BaseValue::same(Value::exact(amounts[index])),
    }
}

#[derive(Clone, Copy)]
pub(super) enum Column {
    Marked(&'static str),
    Informational(&'static str),
}

pub(super) fn compare(
    view: &View<'_>,
    out: &mut Answers<'_>,
    row: MeasureId,
    columns: [Column; 2],
    read: impl Fn(&mut Answers<'_>, SideSet, &Formats) -> Result<Readings, Gap>,
) -> Result<(), Gap> {
    out.looked(row, 0);
    let head = read(out, SideSet::HEAD, view.formats().map_err(Gap::whole)?)?;
    if head.is_empty() {
        return Ok(());
    }
    let mut prior = Vec::new();
    for (i, formats) in view.base_formats().unwrap_or_default().iter().enumerate() {
        prior.push(read(out, SideSet::base(i), formats)?);
    }
    let changes = view.change().map_err(Gap::whole)?;
    let moved: HashSet<_> = changes
        .files
        .iter()
        .filter(|f| f.status == ChangeStatus::Renamed)
        .map(|f| f.path.as_ref())
        .collect();
    for (path, result) in head {
        let amounts = match result {
            Ok(values) => values,
            Err(why) => {
                out.unknown(row, Gap::file(&path, why));
                continue;
            }
        };
        let guessed = moved.contains(path.as_ref());
        let place = Place {
            path: Some(Arc::clone(&path)),
            ..Place::project()
        };
        for (index, column) in columns.into_iter().enumerate() {
            let (Column::Marked(name) | Column::Informational(name)) = column;
            let item = place.clone().named(name);
            let amount = amounts[index];
            if !amount.is_defined() {
                out.unresolved_item(row, item.gap(Reason::Undefined));
                continue;
            }
            // Git reports renames against only the first base. Do not silently
            // turn an uncertain pairing into a newly introduced mismatch.
            let bases = prior
                .iter()
                .enumerate()
                .map(|(i, base)| {
                    if i == 0 && guessed {
                        BaseValue::Unknown(Reason::UnclearLink)
                    } else {
                        previous(base, &path, index)
                    }
                })
                .collect();
            let sides = Sides {
                head: Value::exact(amount),
                bases,
            };
            if matches!(column, Column::Informational(_)) {
                out.informational(row, &item);
            }
            out.value(row, item, sides, Rests::OnPlace);
        }
    }
    Ok(())
}
