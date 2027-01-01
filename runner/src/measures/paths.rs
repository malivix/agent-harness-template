//! Control flow in changed functions. Ask for the graphs only on explicit runs.

mod knots;
mod segments;
#[cfg(test)]
mod tests;

use super::shape::functions::is_unchanged;
use super::{Answers, MeasureId, Unit, UnitName, View, flow_site};
use crate::engine::answer::{Bound, Reason, Rests, Sides, Value};
use crate::engine::facts::RowRef;
use crate::engine::{Project, Work};

pub(super) const UNIT: Paths = Paths;

#[derive(Clone, Copy, Debug)]
pub(super) struct Paths;

const KNOTS: MeasureId = MeasureId("knots");
const PATHS: MeasureId = MeasureId("ball-larus-paths");

impl Unit for Paths {
    fn name(&self) -> UnitName {
        UnitName("paths")
    }

    fn builds(&self, row: MeasureId) -> bool {
        row == PATHS || row == KNOTS
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        out.answer_due(&[PATHS], |out| {
            view.remaining(|local| count_paths(local, out))
        });
        out.answer_due(&[KNOTS], |out| {
            view.remaining(|local| flow_site::ranked::answer(local, out, [KNOTS], knots::count))
        });
        Ok(())
    }
}

fn count_paths(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    if !out.is_due(PATHS) {
        return Ok(());
    }
    let mut examined = 0;
    flow_site::visit(view, |site| {
        if site.same_file {
            return;
        }
        examined += 1;
        let now = match paths(view.head(), site.at, view.work()) {
            Ok(value) => value,
            Err(why) => {
                out.unknown(PATHS, site.place().gap(why));
                return;
            }
        };
        let (same_tokens, [bases]) =
            site.before(view.work(), |p, id, w| paths(p, id, w).map(|v| [v]));
        if same_tokens && now.bound == Bound::Exact && is_unchanged(&bases, now) {
            out.population(PATHS, now.amount.as_number());
            return;
        }
        out.value(
            PATHS,
            site.place(),
            Sides { head: now, bases },
            Rests::OnPlace,
        );
    })?;
    out.looked(PATHS, examined);
    Ok(())
}

fn paths(project: &Project, at: RowRef, work: &Work) -> Result<Value, Reason> {
    segments::count(project.flow(at, work)?, work)
}
