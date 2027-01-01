//! The unit `graph`: cycles, forbidden links and reach in the import graph. Its rows stand in
//! `measures/graph.toml`; those that are not in [`ROWS`] have no honest answer yet.

mod average;
mod centrality;
mod cochange;
mod cut;
mod cycles;
mod fan_out;
mod folders;
mod forbidden;
mod instability;
mod layers;
mod open_ways;
mod potential;
mod reach;
mod side;
mod twins;
mod ways;

pub(super) use twins::renames;
pub(crate) use ways::valid_libraries;

use super::architecture;
use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Gap, Reason};
use crate::engine::{Project, Work};

struct Before<T> {
    network: T,
    twins: twins::Twins,
}

/// Read and pair every graph before reporting values. Each caller pays for
/// its passes over the head modules as well as the base lookup.
fn compared<'a, T>(
    view: &View<'a>,
    read: impl Fn(&'a Project, &Work) -> Result<T, Reason>,
    side: impl Fn(&T) -> &side::Side<'a>,
    passes: u64,
) -> Result<(T, Vec<Before<T>>), Reason> {
    let old = view.bases()?;
    if old.is_empty() {
        return Err(Reason::NoMergeBase);
    }
    let head = read(view.head(), view.work())?;
    let mut bases = Vec::with_capacity(old.len());
    for project in old {
        let network = read(project, view.work())?;
        view.work().draw(
            1 + u64::from(side(&head).count()) * passes + u64::from(side(&network).count()),
        )?;
        let twins = twins::Twins::new(side(&head), side(&network), view.sources());
        bases.push(Before { network, twins });
    }
    Ok((head, bases))
}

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
    (&[architecture::ROW], architecture::answer),
    (&[cycles::NEW, cycles::LARGEST], cycles::answer),
    (&[forbidden::ROW], forbidden::answer),
    (&[reach::ROW], reach::answer),
    (&[fan_out::ROW], fan_out::answer),
    (&[average::ROW], average::answer),
    (&[cut::ROW], cut::answer),
    (&[potential::ROW], potential::answer),
    (&[folders::ROW], folders::answer),
    (&[instability::ROW], instability::answer),
    (&[centrality::ROW], centrality::answer),
    (&[cochange::ROW], cochange::answer),
    (&[layers::ROW], layers::answer),
    (&[ways::ROW], ways::answer),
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
