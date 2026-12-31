//! Names and references that a change can leave behind.

mod documents;
mod mentions;
mod stale;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Gap, Reason};

/// The unit.
pub(super) const UNIT: Names = Names;

/// Compares the names on each side of the change.
#[derive(Clone, Copy, Debug)]
pub(super) struct Names;

impl Unit for Names {
    fn name(&self) -> UnitName {
        UnitName("names")
    }

    fn builds(&self, row: MeasureId) -> bool {
        matches!(row, documents::ROW | stale::ROW)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        if out.is_due(documents::ROW)
            && let Err(reason) = documents::answer(view, out)
        {
            out.unknown(documents::ROW, Gap::whole(reason));
        }
        if out.is_due(stale::ROW)
            && let Err(reason) = stale::answer(view, out)
        {
            out.unknown(stale::ROW, Gap::whole(reason));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
