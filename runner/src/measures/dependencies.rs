//! The unit `dependencies`: imports beside what manifests and lock files say. Its rows stand in
//! `measures/dependencies.toml`; those that are not in [`ROWS`] have no honest answer yet.

mod audit;
mod behind;
mod compare;
mod counts;
mod imported;
mod inventory;
pub(crate) use inventory::{registry, registry_name, valid_exclusion};
mod known;
mod names;
mod optional;
mod steady;
mod unused;

use super::graph::{RowAnswer, answer_all, is_answered};
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::FileText;

/// The unit.
pub(super) const UNIT: Dependencies = Dependencies;

const NAME: UnitName = UnitName("dependencies");

/// Answers the rows about packages.
#[derive(Clone, Copy, Debug)]
pub(super) struct Dependencies;

const ROWS: &[RowAnswer] = &[
    (
        &[imported::INVENTED, imported::UNDECLARED],
        imported::answer,
    ),
    (&[unused::ROW], unused::answer),
    (&[audit::ROW], audit::answer),
    (&[inventory::ROW], inventory::answer),
    (&[counts::ROW], counts::answer),
];

impl Unit for Dependencies {
    fn name(&self) -> UnitName {
        NAME
    }

    fn builds(&self, row: MeasureId) -> bool {
        is_answered(ROWS, row)
    }

    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        optional::note(file, notes)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        answer_all(ROWS, view, out);
        Ok(())
    }
}

#[cfg(test)]
mod audit_tests;
#[cfg(test)]
mod inventory_tests;
#[cfg(test)]
mod tests;
