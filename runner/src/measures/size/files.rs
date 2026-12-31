//! The rows about the length of a file.

use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

use crate::engine::Project;
use crate::engine::answer::{BaseValue, PairKind, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{FileId, SideSet, SourceFile, SourceSet};
use crate::measures::changed::moves;
use crate::measures::shape::functions;
use crate::measures::{Answers, MeasureId, View};

const ROWS: [MeasureId; 2] = [MeasureId("file-length"), MeasureId("lines-of-code")];

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let rows: Vec<MeasureId> = ROWS.into_iter().filter(|row| out.is_due(*row)).collect();
    if rows.is_empty() {
        return Ok(());
    }
    let bases = functions::bases(view)?;
    let set = view.sources();
    let renames = moves(set).map(|(old, now)| (&**now, old));
    let renames: HashMap<&Path, &Path> = renames.collect();
    let old: Vec<_> = (0..bases.len()).map(|at| old_files(set, at)).collect();
    let mut others = Vec::new();
    let mut seen = 0;
    for record in view.head().records() {
        let Some(file) = set.file(record.file) else {
            continue;
        };
        if !file.class.may_get_finding() {
            continue;
        }
        view.work().draw(1)?;
        seen += 1;
        let now = Value::count(u64::from(record.lines.code));
        let path = renames.get(&*file.path).copied().unwrap_or(&file.path);
        let before = bases.iter().zip(&old).enumerate().map(|(at, (base, old))| {
            if file.side.has(SideSet::base(at)) {
                return BaseValue::same(now);
            }
            let old = old.get(path).and_then(|id| Some((*id, set.file(*id)?)));
            old.map_or(BaseValue::Absent, |old| known(base, old, file))
        });
        let before: Vec<BaseValue> = before.collect();
        if functions::is_unchanged(&before, now) {
            others.extend(now.amount.as_number());
            continue;
        }
        for row in &rows {
            let place = Place {
                path: Some(Arc::clone(&file.path)),
                ..Place::project()
            };
            let sides = Sides {
                head: now,
                bases: before.clone(),
            };
            out.value(*row, place, sides, Rests::OnPlace);
        }
    }
    for row in rows {
        out.looked(row, seen);
        out.population(row, others.iter().copied());
    }
    Ok(())
}

/// The versions that stand at the merge base `at` and not in the head, by path.
pub(in crate::measures) fn old_files(set: &SourceSet, at: usize) -> HashMap<&Path, FileId> {
    let is_old = |side: SideSet| side.has(SideSet::base(at)) && !side.has(SideSet::HEAD);
    let old = set.numbered().filter(|(_, file)| is_old(file.side));
    old.map(|(id, file)| (&*file.path, id)).collect()
}

fn known(base: &Project, (id, old): (FileId, &SourceFile), now: &SourceFile) -> BaseValue {
    let Some(record) = base.record(id) else {
        return BaseValue::Unknown(Reason::PartUnread);
    };
    let is_moved = old.path != now.path;
    BaseValue::Known {
        value: Value::count(u64::from(record.lines.code)),
        pair: if is_moved {
            PairKind::Moved
        } else {
            PairKind::Same
        },
        path: is_moved.then(|| Arc::clone(&old.path)),
    }
}
