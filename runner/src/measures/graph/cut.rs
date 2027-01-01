//! A repair hint for the whole graph. Costs on each side are independent
//! of the particular edges chosen on the other side.

mod order;
mod weights;

use std::collections::HashMap;

use super::side::{Counted, Edge, Side};
use crate::engine::answer::{Amount, BaseValue, Gap, Place, Reason, Rests, Sides, Value};
use crate::engine::{Project, Work};
use crate::measures::{Answers, MeasureId, View};
use crate::walk::path_text;
use weights::Weights;

pub(super) const ROW: MeasureId = MeasureId("cheapest-cycle-cut");

#[derive(Default)]
struct Cut {
    total: u32,
    place: Place,
    hints: Vec<String>,
}

impl Cut {
    fn value(&self) -> Value {
        Value::exact(Amount::Number(f64::from(self.total)))
    }

    fn add(&mut self, side: &Side<'_>, edge: Edge, weight: u32, work: &Work) -> Result<(), Reason> {
        self.total = self.total.checked_add(weight).ok_or(Reason::TooLarge)?;
        if self.hints.is_empty() {
            self.place = side.line(edge);
        }
        let from = side.path(edge.from).ok_or(Reason::PartUnread)?;
        let to = side.path(edge.to).ok_or(Reason::PartUnread)?;
        work.draw(1 + from.as_os_str().len() as u64 + to.as_os_str().len() as u64)?;
        self.hints.push(format!(
            "{} -> {} ({weight})",
            path_text(from),
            path_text(to)
        ));
        Ok(())
    }
}

fn choose(project: &Project, work: &Work) -> Result<Cut, Reason> {
    if !project.settings().gaps.is_empty()
        || project.records().iter().any(|file| !file.gaps.is_empty())
    {
        return Err(Reason::PartUnread);
    }
    let side = Side::new(project, Counted::Every, work)?;
    let open = &project.imports(work)?.unresolved;
    work.draw(1 + open.len() as u64 + side.edges.len() as u64)?;
    if open.iter().any(|link| side.module(link.from).is_some()) {
        return Err(Reason::UnclearLink);
    }
    let graph = side.graph()?;
    let parts = graph.components(work)?;
    let mut locations = HashMap::new();
    let mut weights = Weights::new();
    for &edge in &side.edges {
        let (from, to) = (edge.from, edge.to);
        if parts.of[from as usize] != parts.of[to as usize] {
            continue;
        }
        let weight = weights.entry((from, to)).or_default();
        if weight.imports == 0 {
            locations.insert((from, to), edge);
        }
        weight.imports = weight.imports.checked_add(1).ok_or(Reason::TooLarge)?;
    }
    let mut cut = Cut::default();
    if locations.is_empty() {
        return Ok(cut);
    }
    weights::count(project, &side, &mut weights, work)?;
    // The graph indexes paths in order. A tie must not depend on which
    // import was written first, on either side of the change.
    let mut weighted = Vec::with_capacity(weights.len());
    work.draw(u64::from(side.count()) + side.edges.len() as u64)?;
    for from in side.modules() {
        for &to in graph.targets(from) {
            if let Some(weight) = weights.get(&(from, to)) {
                weighted.push((from, to, weight.cost()));
            }
        }
    }
    let rank = order::ranks(side.count(), &weighted, work)?;
    for (from, to, weight) in weighted {
        if rank[from as usize] > rank[to as usize] {
            let edge = locations.get(&(from, to)).ok_or(Reason::Undefined)?;
            cut.add(&side, *edge, weight, work)?;
        }
    }
    Ok(cut)
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|view| {
        if !view.all_files_available() {
            return Err(Reason::PartUnread);
        }
        let bases = view.bases()?;
        if bases.is_empty() {
            return Err(Reason::NoMergeBase);
        }
        let head = choose(view.head(), view.work())?;
        out.looked(ROW, view.head().records().len() as u64);
        let bases = bases
            .iter()
            .map(|base| choose(base, view.work()).map(|cut| BaseValue::same(cut.value())))
            .collect::<Result<_, _>>()?;
        // All imports are resolved. Only references inside an actual cycle
        // can affect the estimate. Acyclic graphs have no such references.
        out.weighed(ROW);
        if head.hints.is_empty() {
            out.population(ROW, [0.0]);
            return Ok(());
        }
        let sides = Sides {
            head: head.value(),
            bases,
        };
        let place = head.place.named(&head.hints.join(", "));
        out.value(ROW, place, sides, Rests::CheckedScope);
        Ok(())
    })
    .map_err(Gap::whole)
}
