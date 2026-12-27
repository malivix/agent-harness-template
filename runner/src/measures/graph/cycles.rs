//! The rows `new-dependency-cycle` and `largest-cyclic-group`.
//!
//! Two modules are in one group when each leads to the other. The change brings a cycle when a group
//! holds two modules that were in no common group before. Then one of its imports is new and joins
//! two old groups: with only old imports and imports inside of old groups, every group would be a
//! part of an old one. So each finding has the line that closed the circle. One more import between
//! two files that needed each other before is no new cycle.
//!
//! In Rust only files of one crate can form a circle, and the compiler reads a crate as a whole. So no
//! such circle is reported there. The size of the largest group counts it.

use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::path::PathBuf;

use super::open_ways::OpenWays;
use super::side::{Counted, Edge, Side};
use super::twins::{Twins, renames};
use crate::engine::answer::{
    BaseMatch, BaseValue, Finding, Gap, Place, Reason, Rests, Sides, Value,
};
use crate::engine::facts::{SideSet, SourceLanguage};
use crate::engine::{Components, Graph, Grouped, Project, Work};
use crate::measures::meaning::Meaning;
use crate::measures::{Answers, MeasureId, View};
use crate::walk::path_text;

pub(super) const NEW: MeasureId = MeasureId("new-dependency-cycle");
pub(super) const LARGEST: MeasureId = MeasureId("largest-cyclic-group");

/// How many modules of the way back a text names.
pub(super) const NAMED: usize = 5;

/// A side with its groups.
struct Groups<'a> {
    side: Side<'a>,
    graph: Graph,
    parts: Components,
    /// Who is needed by whom.
    turned: Graph,
    members: Grouped<u32>,
    open: OpenWays,
}

impl<'a> Groups<'a> {
    fn new(side: Side<'a>, open: OpenWays, work: &Work) -> Result<Self, Reason> {
        let graph = side.graph()?;
        let parts = graph.components(work)?;
        let pairs: Vec<(u32, u32)> = parts.of.iter().copied().zip(0..).collect();
        Ok(Self {
            turned: side.turned()?,
            open,
            side,
            graph,
            members: Grouped::new(parts.count, &pairs),
            parts,
        })
    }

    fn of(&self, module: u32) -> Option<u32> {
        self.parts.of.get(module as usize).copied()
    }

    /// An open way from `from` to `to`.
    fn open_way(&self, from: &[u32], to: &[u32], work: &Work) -> Result<Option<&Gap>, Reason> {
        let graphs = [&self.graph, &self.turned];
        self.open.between(&self.side, graphs, (from, to), work)
    }

    /// True when a certain way leads from `from` to `to`.
    fn leads(&self, from: u32, to: u32, work: &Work) -> Result<bool, Reason> {
        Ok(self.graph.reach_from(&[from], work)?.contains(to))
    }

    /// True for a module whose circles are no fault: one of a Rust crate.
    fn is_free(&self, module: u32) -> bool {
        let path = self.side.path(module);
        path.and_then(SourceLanguage::of) == Some(SourceLanguage::Rust)
    }

    /// The size of the largest group, or 0 without any cycle.
    fn largest(&self) -> u64 {
        let sizes = (0..self.members.len()).map(|part| self.members.of(part).len() as u64);
        sizes.filter(|&size| size > 1).max().unwrap_or(0)
    }
}

/// One merge base beside the head.
struct Before<'a> {
    groups: Groups<'a>,
    twins: Twins,
    pairs: HashSet<(u32, u32)>,
    /// The modules of the head whose file was there and was not read.
    unread: HashMap<u32, Gap>,
    /// Those with an open way that did not stand here.
    fresh: BTreeSet<u32>,
}

impl<'a> Before<'a> {
    fn new(
        head: &Groups<'_>,
        base: Groups<'a>,
        meaning: (usize, &Meaning<'_>),
        view: &View<'_>,
    ) -> Self {
        let pairs = base.side.edges.iter().map(|edge| (edge.from, edge.to));
        let twins = Twins::new(&head.side, &base.side, view.sources());
        let renames = renames(view.sources());
        let alone = head.side.modules();
        let alone = alone.filter(|module| twins.of(*module).is_none());
        let unread = alone.filter_map(|module| {
            let now = head.side.path(module)?;
            let old = renames.get(now).map(PathBuf::as_path);
            let mut paths = [Some(now), old].into_iter().flatten();
            let gap = paths.find_map(|path| base.open.unread(path))?;
            Some((module, gap.clone()))
        });
        let at_base = (&base.open, &twins);
        Self {
            unread: unread.collect(),
            fresh: head.open.new_since(&head.side, at_base, meaning),
            twins,
            pairs: pairs.collect(),
            groups: base,
        }
    }

    /// An open way of the head that can close a circle that was not here: a new one, or an old one
    /// behind a new import. With only old imports and old open ways each circle is an old one.
    fn new_way<'h>(&self, head: &'h Groups<'_>, work: &Work) -> Result<Option<&'h Gap>, Reason> {
        let edges = head.side.edges.iter();
        let joins = edges
            .filter(|edge| !head.is_free(edge.from))
            .filter(|edge| self.is_closed_by(**edge) && head.of(edge.from) != head.of(edge.to));
        let (mut to, mut from): (Vec<u32>, Vec<u32>) =
            joins.map(|edge| (edge.from, edge.to)).unzip();
        let fresh = self.fresh.iter().filter(|module| !head.is_free(**module));
        to.extend(fresh.clone());
        from.extend(fresh);
        head.open_way(&from, &to, work)
    }

    /// True when `edge` is new and joins what was in no common group.
    fn is_closed_by(&self, edge: Edge) -> bool {
        let Some(ends) = self.twins.of(edge.from).zip(self.twins.of(edge.to)) else {
            return true;
        };
        !self.pairs.contains(&ends) && self.groups.of(ends.0) != self.groups.of(ends.1)
    }

    /// Whether the ends of an import that joins them now were in one group already. They were not
    /// when one of them led to the other neither for sure nor over an open way.
    fn had(&self, edge: Edge, work: &Work) -> Result<BaseMatch, Reason> {
        let Some((one, two)) = self.twins.of(edge.from).zip(self.twins.of(edge.to)) else {
            let mut ends = [edge.from, edge.to].into_iter();
            let unread = ends.find_map(|module| self.unread.get(&module));
            return Ok(unread.map_or(BaseMatch::NotThere, |gap| BaseMatch::NotKnown(gap.clone())));
        };
        let mut open = None;
        for (from, to) in [(one, two), (two, one)] {
            let is_way = self.groups.leads(from, to, work)?;
            let way = self.groups.open_way(&[from], &[to], work)?;
            if !is_way && way.is_none() {
                return Ok(BaseMatch::NotThere);
            }
            open = open.or(way);
        }
        Ok(open.map_or(BaseMatch::There, |gap| BaseMatch::NotKnown(gap.clone())))
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let head = groups_of((view.head(), SideSet::HEAD), view).map_err(Gap::whole)?;
    // Without a base the cycles are still there, and nobody knows whether they are new.
    let bases = view.bases().unwrap_or_default().iter().enumerate();
    let before = bases.map(|(at, base)| {
        let meaning = Meaning::new(view, base, at);
        let base = groups_of((base, SideSet::base(at)), view)?;
        Ok(Before::new(&head, base, (at, &meaning), view))
    });
    let before: Vec<Before<'_>> = before.collect::<Result<_, Reason>>().map_err(Gap::whole)?;
    largest(&head, &before, out);
    new_cycles(&head, &before, view, out).map_err(Gap::whole)
}

fn new_cycles(
    head: &Groups<'_>,
    before: &[Before<'_>],
    view: &View<'_>,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    let work = view.work();
    let asked = || {
        let edges = head.side.edges.iter();
        edges.filter(|edge| !head.is_free(edge.from))
    };
    out.looked(NEW, asked().count() as u64);
    let mut inside: HashMap<u32, Vec<Edge>> = HashMap::new();
    for edge in asked() {
        if let Some(part) = head
            .of(edge.from)
            .filter(|&part| head.of(edge.to) == Some(part))
        {
            inside.entry(part).or_default().push(*edge);
        }
    }
    for part in 0..head.members.len() {
        let Some(edges) = inside.get(&part) else {
            continue;
        };
        // Circles are what some tests are made of, and no program loads them.
        if head
            .members
            .of(part)
            .iter()
            .all(|&module| head.side.is_test(module))
        {
            continue;
        }
        let closing: Vec<Option<Edge>> = before
            .iter()
            .map(|base| edges.iter().copied().find(|&edge| base.is_closed_by(edge)))
            .collect();
        let edge = closing.iter().flatten().next().copied();
        // Without a base `closing` is empty, and nobody knows which import was the last.
        let is_old = closing.iter().any(Option::is_none);
        let shown = edge.filter(|_| !is_old);
        let mut finding = found(head, part, shown, work)?;
        let base = |(base, closed): (&Before<'_>, &Option<Edge>)| match closed {
            Some(last) => base.had(*last, work),
            None => Ok(BaseMatch::There),
        };
        let at_base = before.iter().zip(&closing).map(base);
        finding.at_base = at_base.collect::<Result<_, Reason>>()?;
        out.finding(NEW, finding);
    }
    weigh(head, before, view, out)
}

/// Names an open way of the head that can close a new circle. A circle that is old beside one merge
/// base is old, so each of them must leave a way.
fn weigh(
    head: &Groups<'_>,
    before: &[Before<'_>],
    view: &View<'_>,
    out: &mut Answers<'_>,
) -> Result<(), Reason> {
    if before.is_empty() {
        return Ok(());
    }
    let ways = before.iter().map(|base| base.new_way(head, view.work()));
    let ways: Vec<Option<&Gap>> = ways.collect::<Result<_, _>>()?;
    if let Some(gap) = ways.iter().copied().reduce(Option::and).flatten() {
        out.unknown(NEW, gap.clone());
    }
    for gap in head.open.gaps() {
        out.unknown_before(NEW, gap.clone());
    }
    if view.list_gaps().next().is_none() {
        out.weighed(NEW);
    }
    Ok(())
}

/// The finding for a group. With the import that closed it, it names the way back.
fn found(head: &Groups<'_>, part: u32, edge: Option<Edge>, work: &Work) -> Result<Finding, Reason> {
    let members = head.members.of(part);
    let size = members.len();
    let name = |module: u32| head.side.path(module).map_or_default(path_text);
    let mut finding = if let Some(edge) = edge {
        let way = way_back(head, edge, work)?;
        let over = way.iter().take(NAMED).map(|&module| name(module));
        let over = over.collect::<Vec<_>>().join(", ");
        let rest = way.len().saturating_sub(NAMED);
        let rest = if rest == 0 {
            String::new()
        } else {
            format!(" and {rest} more")
        };
        let how = if way.is_empty() {
            "directly".to_owned()
        } else {
            format!("over {over}{rest}")
        };
        let (from, to) = (name(edge.from), name(edge.to));
        let text = format!("{from} now imports {to}, which leads back to it {how}");
        Finding::new(head.side.line(edge), text)
    } else {
        let first = members.first().map(|&module| head.side.place(module));
        let text = format!("{size} modules import each other in a circle");
        Finding::new(first.unwrap_or_else(Place::project), text)
    };
    finding.sides = Sides::head(Value::count(size as u64));
    Ok(finding)
}

/// The modules between the end of `edge` and its start, on a shortest way back.
fn way_back(head: &Groups<'_>, edge: Edge, work: &Work) -> Result<Vec<u32>, Reason> {
    let mut came_from: HashMap<u32, u32> = HashMap::new();
    let mut open = VecDeque::from([edge.to]);
    let part = head.of(edge.to);
    while let Some(module) = open.pop_front() {
        if module == edge.from {
            break;
        }
        let targets = head.graph.targets(module);
        work.draw(1 + targets.len() as u64)?;
        for &next in targets {
            if next != edge.to && head.of(next) == part && !came_from.contains_key(&next) {
                came_from.insert(next, module);
                open.push_back(next);
            }
        }
    }
    let steps = std::iter::successors(came_from.get(&edge.from), |at| came_from.get(at));
    let mut way: Vec<u32> = steps.copied().filter(|&module| module != edge.to).collect();
    way.reverse();
    Ok(way)
}

fn largest(head: &Groups<'_>, before: &[Before<'_>], out: &mut Answers<'_>) {
    out.looked(LARGEST, head.side.edges.len() as u64);
    if head.side.modules().next().is_none() {
        return;
    }
    let bases = before.iter();
    let bases = bases.map(|base| BaseValue::same(Value::count(base.groups.largest())));
    let sides = Sides {
        head: Value::count(head.largest()),
        bases: bases.collect(),
    };
    out.value(LARGEST, Place::project(), sides, Rests::OnScope);
}

fn groups_of<'a>(
    (project, at): (&'a Project, SideSet),
    view: &View<'a>,
) -> Result<Groups<'a>, Reason> {
    let side = Side::new(project, Counted::AtLoad, view.work())?;
    let open = OpenWays::new(&side, (project, at), view)?;
    Groups::new(side, open, view.work())
}
