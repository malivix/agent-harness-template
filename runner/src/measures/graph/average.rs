//! Average cumulative dependency. The graph counts other modules, so add self once.

use super::side::{Counted, Side};
use crate::engine::Project;
use crate::engine::answer::{Amount, BaseValue, Gap, Place, Reason, Rests, Sides, Value};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("reach-acd");

fn average(project: &Project, view: &View<'_>) -> Result<(Value, u32), Reason> {
    let work = view.work();
    let side = Side::new(project, Counted::Every, work)?;
    let open = &project.imports(work)?.unresolved;
    work.draw(1 + open.len() as u64)?;
    if open.iter().any(|link| side.module(link.from).is_some()) {
        return Err(Reason::UnclearLink);
    }
    let counts = side.graph()?.reach_counts(work)?;
    work.draw(1 + counts.len() as u64)?;
    // File numbers can have holes. Count only representatives, once per Go package.
    let mut total = 0_u32;
    let mut modules = 0_u32;
    for module in side.modules() {
        let others = counts.get(module as usize).ok_or(Reason::Undefined)?;
        total = total.checked_add(others + 1).ok_or(Reason::TooLarge)?;
        modules += 1;
    }
    if modules == 0 {
        return Err(Reason::Undefined);
    }
    let mean = f64::from(total) / f64::from(modules);
    Ok((Value::exact(Amount::Number(mean)), modules))
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|view| {
        let bases = view.bases()?;
        if bases.is_empty() {
            return Err(Reason::NoMergeBase);
        }
        let (head, count) = average(view.head(), view)?;
        let bases = bases
            .iter()
            .map(|base| average(base, view).map(|(value, _)| BaseValue::same(value)))
            .collect::<Result<_, _>>()?;
        out.looked(ROW, u64::from(count));
        out.value(ROW, Place::project(), Sides { head, bases }, Rests::OnScope);
        Ok(())
    })
    .map_err(Gap::whole)
}
