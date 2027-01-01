//! The unit `graph`: cycles, forbidden links and reach in the import graph. Its rows stand in
//! `measures/graph.toml`; those that are not in [`ROWS`] have no honest answer yet.

mod average;
mod cut;
mod cycles;
mod fan_out;
mod folders;
mod forbidden;
mod instability;
mod open_ways;
mod potential;
mod reach;
mod side;
mod twins;

pub(super) use twins::renames;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Gap, Reason};

/// The unit.
pub(super) const UNIT: GraphRows = GraphRows;

/// Answers the rows about the import graph.
#[derive(Clone, Copy, Debug)]
pub(super) struct GraphRows;

/// Rows that share their work, and their answer. An error is a gap of these rows alone.
pub(super) type RowAnswer = (
    &'static [MeasureId],
    fn(&View<'_>, &mut Answers<'_>) -> Result<(), Gap>,
);

const ROWS: &[RowAnswer] = &[
    (&[cycles::NEW, cycles::LARGEST], cycles::answer),
    (&[forbidden::ROW], forbidden::answer),
    (&[reach::ROW], reach::answer),
    (&[fan_out::ROW], fan_out::answer),
    (&[average::ROW], average::answer),
    (&[cut::ROW], cut::answer),
    (&[potential::ROW], potential::answer),
    (&[folders::ROW], folders::answer),
    (&[instability::ROW], instability::answer),
];

impl Unit for GraphRows {
    fn name(&self) -> UnitName {
        UnitName("graph")
    }

    fn builds(&self, row: MeasureId) -> bool {
        is_answered(ROWS, row)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        answer_all(ROWS, view, out);
        Ok(())
    }
}

/// True when one of `rows` answers `row`.
pub(super) fn is_answered(rows: &[RowAnswer], row: MeasureId) -> bool {
    rows.iter().any(|(own, _)| own.contains(&row))
}

/// Answers the due ones of `rows`.
pub(super) fn answer_all(rows: &[RowAnswer], view: &View<'_>, out: &mut Answers<'_>) {
    for (own, answer) in rows {
        if own.iter().any(|row| out.is_due(*row))
            && let Err(gap) = answer(view, out)
        {
            for row in *own {
                out.unknown(*row, gap.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests;
