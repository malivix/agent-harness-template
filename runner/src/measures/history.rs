//! The unit `history`: what past commits say about the change and about who knows the code. Its rows
//! stand in `measures/history.toml`.
//!
//! The rows about people are off until the owner turns them on. They print numbers and paths, never
//! a name, an address or a hash.

mod people;
mod sizes;

use super::{Answers, MeasureId, Unit, UnitName, View};
use crate::engine::answer::{Finding, Gap, Place, Reason};

/// The unit.
pub(super) const UNIT: PastCommits = PastCommits;

/// The row whose answer is that of the view of the change.
pub(crate) const FIXES: &str = "fix-without-test";

/// The rows that look at the commits of 12 months.
pub(crate) const OF_YEAR: &[&str] = &[
    "unstable-interface-crossing",
    "half-finished-move",
    "stale-flags",
    sizes::ROW.0,
    people::EXPERIENCE.0,
    people::OWNERS.0,
    people::TRUCK.0,
];

/// Answers the five rows.
#[derive(Clone, Copy, Debug)]
pub(super) struct PastCommits;

/// One row: its name and its answer. An error of a row is a gap of that row alone.
type Answer = fn(&View<'_>, &mut Answers<'_>) -> Result<(), Reason>;

const ROWS: &[(MeasureId, Answer)] = &[
    (MeasureId(FIXES), fixes),
    (sizes::ROW, sizes::answer),
    (people::EXPERIENCE, people::experience),
    (people::OWNERS, people::owners),
    (people::TRUCK, people::truck),
];

impl Unit for PastCommits {
    fn name(&self) -> UnitName {
        UnitName("history")
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for &(row, answer) in ROWS {
            if !out.is_due(row) {
                continue;
            }
            out.looked(row, 0);
            if let Err(reason) = answer(view, out) {
                out.unknown(row, Gap::whole(reason));
            }
        }
        Ok(())
    }
}

/// The commits that the view of the change names too.
fn fixes(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let row = MeasureId(FIXES);
    out.looked(row, 1);
    for text in view.fixes()? {
        out.finding(row, Finding::new(Place::project(), text.clone()));
    }
    Ok(())
}

#[cfg(test)]
mod tests;
