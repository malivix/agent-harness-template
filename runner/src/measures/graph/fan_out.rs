//! The row `fan-in-fan-out`: how many modules of the project a module of the
//! product imports.

use std::collections::HashSet;

use super::side::{Counted, Side};
use super::twins::{Twins, touched};
use crate::engine::answer::{Amount, Bound, Gap, Reason, Rests, Sides, Value};
use crate::engine::{Graph, Project};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("fan-in-fan-out");

/// A side with the modules that have an import without a target.
struct Counts<'a> {
    side: Side<'a>,
    graph: Graph,
    open: HashSet<u32>,
}

impl<'a> Counts<'a> {
    fn new(project: &'a Project, view: &View<'_>) -> Result<Self, Reason> {
        let side = Side::new(project, Counted::Needed, view.work())?;
        let unclear = project.imports(view.work())?.unresolved.iter();
        let open = unclear.filter_map(|own| side.module(own.from)).collect();
        Ok(Self {
            graph: side.graph()?,
            open,
            side,
        })
    }

    /// The value rests on the imports of the module alone. One of them without a target can lead to
    /// one more module.
    fn value(&self, module: u32) -> Value {
        let bound = if self.open.contains(&module) {
            Bound::AtLeast
        } else {
            Bound::Exact
        };
        Value {
            amount: Amount::Count(self.graph.targets(module).len() as u64),
            bound,
        }
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let head = Counts::new(view.head(), view).map_err(Gap::whole)?;
    let bases = view.bases().unwrap_or_default().iter();
    let bases = bases.map(|base| {
        let base = Counts::new(base, view)?;
        let twins = Twins::new(&head.side, &base.side, view.sources());
        Ok((base, twins))
    });
    let bases: Vec<_> = bases.collect::<Result<_, Reason>>().map_err(Gap::whole)?;
    let touched = touched(&head.side, view.sources());
    let mut others = Vec::new();
    for module in head.side.modules() {
        // A test imports what it tests, and nothing breaks behind it.
        if head.side.is_test(module) {
            continue;
        }
        out.looked(ROW, 1);
        let value = head.value(module);
        if !touched.contains(&module) {
            others.extend(value.amount.as_number());
            continue;
        }
        let bases = bases.iter();
        let bases = bases.map(|(base, twins)| twins.value(module, |twin| base.value(twin)));
        let sides = Sides {
            head: value,
            bases: bases.collect(),
        };
        out.value(ROW, head.side.place(module), sides, Rests::OnPlace);
    }
    out.population(ROW, others);
    Ok(())
}
