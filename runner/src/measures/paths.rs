//! Control flow in changed functions. Ask for the graphs only on explicit runs.

mod segments;
#[cfg(test)]
mod tests;

use super::shape::functions::{Old, bases, is_unchanged, old};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{BaseValue, Bound, PairKind, Place, Reason, Rests, Sides, Value};
use crate::engine::facts::{FunctionFlags, RowRef, SideSet, SourceFile};
use crate::engine::{Project, Work};

pub(super) const UNIT: Paths = Paths;

#[derive(Clone, Copy, Debug)]
pub(super) struct Paths;

const PATHS: MeasureId = MeasureId("ball-larus-paths");

impl Unit for Paths {
    fn name(&self) -> UnitName {
        UnitName("paths")
    }

    fn builds(&self, row: MeasureId) -> bool {
        row == PATHS
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        if !out.is_due(PATHS) {
            return Ok(());
        }
        let earlier = bases(view)?;
        let head = view.head();
        let mut examined = 0;
        for record in head.records() {
            let Some(file) = view.sources().file(record.file) else {
                continue;
            };
            if !file.class.may_get_finding() {
                continue;
            }
            view.work()
                .draw(record.functions.len() as u64 * (1 + earlier.len() as u64))?;
            let same_file = (0..earlier.len()).all(|i| file.side.has(SideSet::base(i)));
            for (row, function) in (0..).zip(&record.functions) {
                if function.flags.has(FunctionFlags::NO_BODY) {
                    continue;
                }
                examined += 1;
                if same_file {
                    continue;
                }
                let at = RowRef {
                    file: record.file,
                    row,
                };
                let paired: Vec<_> = earlier
                    .iter()
                    .enumerate()
                    .map(|(i, base)| (base, old(base, i, at, file)))
                    .collect();
                let same_tokens = paired.iter().all(|(base, prior)| match prior {
                    Old::At(id, pair) if *pair != PairKind::Guessed => {
                        base.function(*id).is_some_and(|f| f.body == function.body)
                    }
                    Old::At(..) | Old::Absent | Old::Unknown => false,
                });
                let place =
                    Place::lines(&file.path, function.lines).named(head.name(function.name));
                let now = match paths(head, at, view.work()) {
                    Ok(value) => value,
                    Err(why) => {
                        out.unknown(PATHS, place.gap(why));
                        continue;
                    }
                };
                let before: Vec<_> = paired
                    .iter()
                    .map(|(base, prior)| previous(view, base, prior, file))
                    .collect();
                // Python indentation can change the graph without changing any tokens.
                if same_tokens && now.bound == Bound::Exact && is_unchanged(&before, now) {
                    continue;
                }
                out.value(
                    PATHS,
                    place,
                    Sides {
                        head: now,
                        bases: before,
                    },
                    Rests::OnPlace,
                );
            }
        }
        out.looked(PATHS, examined);
        Ok(())
    }
}

fn paths(project: &Project, at: RowRef, work: &Work) -> Result<Value, Reason> {
    segments::count(project.flow(at, work)?, work)
}

fn previous(view: &View<'_>, base: &Project, prior: &Old, file: &SourceFile) -> BaseValue {
    let (at, pair) = match prior {
        Old::Absent => return BaseValue::Absent,
        Old::Unknown => return BaseValue::Unknown(Reason::PartUnread),
        Old::At(at, pair) => (*at, *pair),
    };
    if base
        .function(at)
        .is_some_and(|f| f.flags.has(FunctionFlags::NO_BODY))
    {
        return BaseValue::Absent;
    }
    let path = view
        .sources()
        .file(at.file)
        .filter(|old| old.path != file.path)
        .map(|old| std::sync::Arc::clone(&old.path));
    match paths(base, at, view.work()) {
        Ok(value) => BaseValue::Known { value, pair, path },
        Err(why) => BaseValue::Unknown(why),
    }
}
