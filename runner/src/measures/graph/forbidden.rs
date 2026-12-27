//! The row `forbidden-link`: an import that goes up the declared layers.

use std::collections::HashSet;
use std::path::Path;
use std::sync::Arc;

use super::side::{Counted, Edge, Side};
use super::twins::Twins;
use crate::engine::answer::{BaseMatch, Finding, Gap, Place, Reason};
use crate::measures::{Answers, MeasureId, View};
use crate::walk::{path_text, selects};

pub(super) const ROW: MeasureId = MeasureId("forbidden-link");

/// The layer of each module, from the first list that fits. A module is a file, and for a folder
/// of Go the file that gives its number stands for all.
struct Layers<'a> {
    order: &'a [Vec<String>],
    of: Vec<Option<usize>>,
}

impl<'a> Layers<'a> {
    fn new(order: &'a [Vec<String>], side: &Side<'_>, view: &View<'_>) -> Result<Self, Reason> {
        let globs: usize = order.iter().map(Vec::len).sum();
        let mut of = vec![None; side.count() as usize];
        for module in side.modules() {
            view.work().draw(1 + globs as u64)?;
            let path = side.file(module).map(|file| path_text(&file.path));
            let layer = path.and_then(|path| order.iter().position(|own| selects(own, &path)));
            if let Some(slot) = of.get_mut(module as usize) {
                *slot = layer;
            }
        }
        Ok(Self { order, of })
    }

    fn of(&self, module: u32) -> Option<usize> {
        self.of.get(module as usize).copied().flatten()
    }

    /// The layers with a module of `side`.
    fn used(&self, side: &Side<'_>) -> HashSet<usize> {
        side.modules()
            .filter_map(|module| self.of(module))
            .collect()
    }

    /// The globs of the layer that `edge` must not reach.
    fn forbidden(&self, edge: Edge) -> Option<[String; 2]> {
        let (from, to) = (self.of(edge.from)?, self.of(edge.to)?);
        let name = |layer: usize| self.order.get(layer).map(|own| own.join(", "));
        (to < from).then_some([name(from)?, name(to)?])
    }
}

/// One merge base, judged by the rules of the head.
struct Before<'a> {
    layers: Layers<'a>,
    used: HashSet<usize>,
    /// The links that these rules forbid.
    links: HashSet<(u32, u32)>,
    twins: Twins,
}

impl<'a> Before<'a> {
    fn new(
        head: &Side<'_>,
        base: &Side<'_>,
        order: &'a [Vec<String>],
        view: &View<'_>,
    ) -> Result<Self, Reason> {
        let layers = Layers::new(order, base, view)?;
        let links = base.edges.iter();
        let links = links.filter(|edge| layers.forbidden(**edge).is_some());
        Ok(Self {
            links: links.map(|edge| (edge.from, edge.to)).collect(),
            used: layers.used(base),
            twins: Twins::new(head, base, view.sources()),
            layers,
        })
    }

    /// A link that moved into another layer was there and was allowed.
    fn has_link(&self, edge: Edge) -> bool {
        let ends = self.twins.of(edge.from).zip(self.twins.of(edge.to));
        ends.is_some_and(|ends| self.links.contains(&ends))
    }

    fn has_loose(&self, module: u32) -> bool {
        let twin = self.twins.of(module);
        twin.is_some_and(|twin| self.layers.of(twin).is_none())
    }
}

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Gap> {
    let declared = view.declared().map_err(Gap::whole)?;
    if declared.layers.order.is_empty() {
        return Err(Gap::file(&rule_file(), Reason::NothingDeclared));
    }
    judge(view, &declared.layers.order, out).map_err(Gap::whole)
}

fn rule_file() -> Arc<Path> {
    Arc::from(Path::new("harness/declared.toml"))
}

fn judge(view: &View<'_>, order: &[Vec<String>], out: &mut Answers<'_>) -> Result<(), Reason> {
    let head = Side::new(view.head(), Counted::Every, view.work())?;
    let layers = Layers::new(order, &head, view)?;
    out.looked(ROW, head.edges.len() as u64);
    let bases = view.bases().unwrap_or_default().iter().map(|base| {
        let base = Side::new(base, Counted::Every, view.work())?;
        Before::new(&head, &base, order, view)
    });
    let bases: Vec<Before<'_>> = bases.collect::<Result<_, Reason>>()?;
    let mut seen = HashSet::new();
    for edge in &head.edges {
        let Some([from, to]) = layers.forbidden(*edge) else {
            continue;
        };
        // One finding for each pair, at its first import.
        if !seen.insert((edge.from, edge.to)) {
            continue;
        }
        let target = head.path(edge.to).map_or_default(path_text);
        let text = format!("the layer {from} must not use {to}, and this imports {target}");
        let mut finding = Finding::new(head.line(*edge), text);
        finding.at_base = bases
            .iter()
            .map(|base| BaseMatch::from(base.has_link(*edge)))
            .collect();
        out.finding(ROW, finding);
    }
    for module in head.modules().filter(|&module| layers.of(module).is_none()) {
        let mut finding = Finding::new(head.place(module), "it is in no declared layer");
        finding.at_base = bases
            .iter()
            .map(|base| BaseMatch::from(base.has_loose(module)))
            .collect();
        out.finding(ROW, finding);
    }
    let used = layers.used(&head);
    for (at, globs) in order
        .iter()
        .enumerate()
        .filter(|(at, _)| !used.contains(at))
    {
        let text = format!("no file is in the declared layer {}", globs.join(", "));
        let place = Place {
            path: Some(rule_file()),
            ..Place::project()
        };
        let mut finding = Finding::new(place, text);
        // It guarded nothing before either, when it was declared then.
        let rules = view.base_declared().unwrap_or_default().iter();
        let was_empty = bases.iter().zip(rules).map(|(base, rules)| {
            BaseMatch::from(!base.used.contains(&at) && rules.layers.order.contains(globs))
        });
        finding.at_base = was_empty.collect();
        out.finding(ROW, finding);
    }
    Ok(())
}
