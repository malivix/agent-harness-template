//! The unit `shape`: how branched and how deep a function is. Its rows stand in
//! `measures/shape.toml`.
//!
//! The unit `size` uses the same pass over the kept functions.

pub(super) mod formulas;
pub(super) mod functions;
pub(super) mod passes;
pub(super) mod types;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::Notes;
use crate::engine::answer::Reason;
use crate::engine::facts::FileText;
use functions::Formula;

/// The unit.
pub(super) const UNIT: Shape = Shape;

/// Answers its rows from the counts that the engine keeps.
#[derive(Clone, Copy, Debug)]
pub(super) struct Shape;

const NAME: UnitName = UnitName("shape");

const ROWS: &[(MeasureId, Formula)] = &[
    (MeasureId("cyclomatic-complexity"), |own| {
        Some(formulas::cyclomatic(own))
    }),
    (MeasureId("nesting-depth"), |own| Some(formulas::depth(own))),
    (MeasureId("cognitive-complexity"), |own| {
        Some(formulas::cognitive(own))
    }),
    (MeasureId("npath-acpath"), |own| Some(formulas::paths(own))),
    (MeasureId("cyclomatic-variants"), |own| {
        Some(formulas::strict(own))
    }),
    (MeasureId("abc-size"), |own| Some(formulas::abc(own))),
    (MeasureId("maintainability-index"), |own| {
        Some(formulas::maintainability(own))
    }),
];

impl Unit for Shape {
    fn name(&self) -> UnitName {
        NAME
    }

    fn read(&self, file: &FileText<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
        passes::note(file, notes, |_, _| 1)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        functions::answer(view, NAME, ROWS, out)?;
        types::answer(view, MeasureId("wmc-nom-fields"), types::Part::Methods, out)
    }
}

#[cfg(test)]
pub(super) mod tests;
