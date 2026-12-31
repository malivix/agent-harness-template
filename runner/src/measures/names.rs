//! Names and references that a change can leave behind.

mod claims;
mod definitions;
mod documents;
mod mentions;
mod reach;
mod stale;
mod visibility;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Gap, Reason};

/// The unit.
pub(super) const UNIT: Names = Names;

/// Compares the names on each side of the change.
#[derive(Clone, Copy, Debug)]
pub(super) struct Names;

type Answer = fn(&View<'_>, &mut Answers<'_>) -> Result<(), Reason>;

const ROWS: &[(MeasureId, Answer)] = &[
    (claims::ROW, claims::answer),
    (definitions::ROW, definitions::answer),
    (documents::ROW, documents::answer),
    (stale::ROW, stale::answer),
];

impl Unit for Names {
    fn name(&self) -> UnitName {
        UnitName("names")
    }

    fn builds(&self, row: MeasureId) -> bool {
        reach::ROWS.contains(&row)
            || visibility::ROWS.contains(&row)
            || ROWS.iter().any(|&(id, _)| id == row)
    }

    fn read(
        &self,
        file: &crate::engine::facts::FileText<'_>,
        notes: &mut crate::engine::Notes<'_>,
    ) -> Result<(), Reason> {
        definitions::note(file, notes)?;
        reach::note(file, notes)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for &(row, answer) in ROWS {
            if out.is_due(row)
                && let Err(reason) = answer(view, out)
            {
                out.unknown(row, Gap::whole(reason));
            }
        }
        if reach::ROWS.iter().any(|&row| out.is_due(row))
            && let Err(reason) = reach::answer(view, out)
        {
            for row in reach::ROWS {
                out.unknown(row, Gap::whole(reason));
            }
        }
        if visibility::ROWS.iter().any(|&row| out.is_due(row))
            && let Err(reason) = visibility::answer(view, out)
        {
            for row in visibility::ROWS {
                out.unknown(row, Gap::whole(reason));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
