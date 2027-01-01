//! Count repeated joint edits only along actual import links. Independent
//! distributions keep a one-way interface separate from a crossing.
mod edits;

use super::side::Side;
use crate::engine::answer::{Gap, Reason, Rests, Sides, Value};
use crate::measures::{Answers, MeasureId, View};

pub(super) const ROW: MeasureId = MeasureId("unstable-interface-crossing");

#[derive(Default, Clone, Copy)]
struct Neighbors {
    users: u32,
    needs: u32,
}

fn counts(side: &Side<'_>, view: &View<'_>) -> Result<Vec<Neighbors>, Reason> {
    let work = view.work();
    work.draw(1 + u64::from(side.count()) * 5 + side.edges.len() as u64)?;
    let graph = side.graph()?;
    let edits = edits::index(side, view)?;
    let mut result = vec![Neighbors::default(); side.count() as usize];
    for from in side.modules() {
        for &to in graph.targets(from) {
            if edits.together(from, to, work)? {
                result[from as usize].needs += 1;
                result[to as usize].users += 1;
            }
        }
    }
    Ok(result)
}

#[derive(Clone, Copy)]
enum Kind {
    Interface,
    Crossing,
}
impl Kind {
    fn name(self) -> &'static str {
        match self {
            Self::Interface => "unstable interface",
            Self::Crossing => "crossing",
        }
    }
    fn count(self, links: Neighbors) -> u32 {
        match self {
            Self::Interface => links.users,
            Self::Crossing => links.users.min(links.needs),
        }
    }
    fn minimum(self) -> u32 {
        match self {
            Self::Interface => 11,
            Self::Crossing => 5,
        }
    }
    fn explain(self, links: Neighbors) -> String {
        match self {
            Self::Interface => format!(
                "{} users changed with this module in at least three commits each.",
                links.users
            ),
            Self::Crossing => format!(
                "{} users and {} dependencies changed with this module in at least three commits each. The smaller count is shown.",
                links.users, links.needs
            ),
        }
    }
}

fn report(side: &Side<'_>, counts: &[Neighbors], kind: Kind, out: &mut Answers<'_>) {
    let name = kind.name();
    let mut population = Vec::new();
    for module in side.modules() {
        let links = counts[module as usize];
        let count = kind.count(links);
        population.push(f64::from(count));
        let place = side.place(module).named(name);
        if count < kind.minimum() {
            out.informational_by_default(ROW, &place);
        }
        if count > 0 {
            out.explain(ROW, &place, kind.explain(links));
        }
        out.value(
            ROW,
            place,
            Sides::head(Value::count(u64::from(count))),
            Rests::OnScope,
        );
    }
    out.distribution(ROW, name, population);
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    view.remaining(|view| {
        let side = Side::resolved(view.head(), view.work())?;
        let counts = counts(&side, view)?;
        out.looked(ROW, side.modules().count() as u64);
        report(&side, &counts, Kind::Interface, out);
        report(&side, &counts, Kind::Crossing, out);
        Ok(())
    })
    .map_err(Gap::whole)
}
