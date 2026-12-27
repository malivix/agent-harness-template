//! The row `reach-of-change`: how many modules need a changed module, directly or over others.

use super::side::{Counted, Side};
use super::twins::{Twins, touched};
use crate::engine::Project;
use crate::engine::answer::{Gap, Reason, Rests, Sides, Value};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("reach-of-change");

struct Reach<'a> {
    side: Side<'a>,
    counts: Vec<u32>,
}

impl<'a> Reach<'a> {
    fn new(project: &'a Project, view: &View<'_>) -> Result<Self, Reason> {
        let side = Side::new(project, Counted::Every, view.work())?;
        let counts = side.turned()?.reach_counts(view.work())?;
        Ok(Self { side, counts })
    }

    fn of(&self, module: u32) -> u32 {
        self.counts.get(module as usize).copied().unwrap_or(0)
    }

    fn value(&self, module: u32) -> Value {
        Value::count(self.of(module).into())
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let head = Reach::new(view.head(), view).map_err(Gap::whole)?;
    let bases = view.bases().unwrap_or_default().iter();
    let bases = bases.map(|base| {
        let base = Reach::new(base, view)?;
        let twins = Twins::new(&head.side, &base.side, view.sources());
        Ok((base, twins))
    });
    let bases: Vec<_> = bases.collect::<Result<_, Reason>>().map_err(Gap::whole)?;
    let touched = touched(&head.side, view.sources());
    let modules = head.side.modules();
    let others = modules.filter(|module| !touched.contains(module));
    out.population(ROW, others.map(|module| f64::from(head.of(module))));
    out.looked(ROW, head.side.modules().count() as u64);
    for module in head
        .side
        .modules()
        .filter(|module| touched.contains(module))
    {
        let bases = bases.iter();
        let bases = bases.map(|(base, twins)| twins.value(module, |twin| base.value(twin)));
        let sides = Sides {
            head: head.value(module),
            bases: bases.collect(),
        };
        out.value(ROW, head.side.place(module), sides, Rests::OnScope);
    }
    Ok(())
}
