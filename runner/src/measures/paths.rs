//! Control flow in changed functions. Ask for the graphs only on explicit runs.

mod design;
mod essential;
mod knots;
mod live;
#[cfg(test)]
mod loop_tests;
mod loops;
mod segments;
#[cfg(test)]
mod tests;

use super::shape::functions::is_unchanged;
use super::{Answers, MeasureId, Unit, UnitName, View, flow_site};
use crate::engine::answer::{Bound, Reason, Rests, Sides};
use crate::engine::facts::RowRef;
use crate::engine::{Project, Work};

pub(super) const UNIT: Paths = Paths;

#[derive(Clone, Copy, Debug)]
pub(super) struct Paths;

const LOOPS: MeasureId = MeasureId("loop-termination");
const DESIGN: MeasureId = MeasureId("module-design-complexity");
const ESSENTIAL: MeasureId = MeasureId("essential-complexity");
const KNOTS: MeasureId = MeasureId("knots");
const PATHS: MeasureId = MeasureId("ball-larus-paths");

impl Unit for Paths {
    fn name(&self) -> UnitName {
        UnitName("paths")
    }

    fn builds(&self, row: MeasureId) -> bool {
        matches!(row, PATHS | KNOTS | ESSENTIAL | DESIGN | LOOPS)
    }

    fn read(
        &self,
        file: &crate::engine::facts::FileText<'_>,
        notes: &mut crate::engine::Notes<'_>,
    ) -> Result<(), Reason> {
        loops::read(file, notes)
    }

    fn run(&self, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
        for row in [PATHS, ESSENTIAL] {
            out.answer_due(&[row], |out| {
                view.remaining(|local| compare(row, local, out))
            });
        }
        out.answer_due(&[KNOTS], |out| {
            view.remaining(|local| flow_site::ranked::answer(local, out, [KNOTS], knots::count))
        });
        out.answer_due(&[DESIGN], |out| {
            view.remaining(|local| design::answer(local, out))
        });
        out.answer_due(&[LOOPS], |out| {
            view.remaining(|local| loops::answer(local, out))
        });
        Ok(())
    }
}

fn compare(row: MeasureId, view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let measure = |project: &Project, at: RowRef, work: &Work| {
        let graph = project.flow(at, work)?;
        if row == ESSENTIAL {
            essential::count(graph, work)
        } else {
            segments::count(graph, work)
        }
    };
    let mut examined = 0;
    flow_site::visit(view, |site| {
        if site.same_file {
            return;
        }
        examined += 1;
        let now = match measure(view.head(), site.at, view.work()) {
            Ok(value) => value,
            Err(why) => {
                out.unknown(row, site.place().gap(why));
                return;
            }
        };
        let (same_tokens, [bases]) =
            site.before(view.work(), |p, id, w| measure(p, id, w).map(|v| [v]));
        if same_tokens && now.bound == Bound::Exact && is_unchanged(&bases, now) {
            out.population(row, now.amount.as_number());
            return;
        }
        out.value(
            row,
            site.place(),
            Sides { head: now, bases },
            Rests::OnPlace,
        );
    })?;
    out.looked(row, examined);
    Ok(())
}
