//! Count unique ancestors, available names and directed links between unrelated classes.
use super::super::super::relations::{ClassLinks, Unclear};
use super::super::graph::Family;
use super::members::{Declarations, Names};
use crate::engine::Work;
use crate::engine::answer::{Amount, Reason};
use std::collections::{BTreeSet, HashSet};

pub(super) fn ratio(part: u64, whole: u64) -> Option<f64> {
    Amount::Share { part, whole }.as_number()
}
#[derive(Default)]
pub(super) struct Mean {
    sum: f64,
    count: u32,
}
impl Mean {
    fn add(&mut self, part: u64, whole: u64) {
        if let Some(value) = ratio(part, whole) {
            self.sum += value;
            self.count += 1;
        }
    }
    pub(super) fn value(&self) -> Option<f64> {
        (self.count > 0).then(|| self.sum / f64::from(self.count))
    }
}
#[derive(Default)]
pub(super) struct Members {
    pub declared: u64,
    pub hidden: u64,
    pub protected: u64,
    pub visible_to_children: u64,
    pub inherited: u64,
}
impl Members {
    fn add(&mut self, own: &Names, n: u64) {
        self.declared += own.count();
        self.hidden += own.hidden;
        self.protected += own.protected;
        self.inherited += n;
    }
}

#[derive(Default)]
pub(super) struct Totals {
    pub count: u64,
    pub methods: Members,
    pub fields: Members,
    pub overrides: u64,
    pub opportunities: u64,
    pub directed: u64,
    pub ancestors: u64,
    pub hierarchies: u64,
    pub typed: u64,
    pub composed: u64,
    pub polymorphic: u64,
    pub encapsulation: Mean,
    pub cohesion: Mean,
    pub abstraction: Mean,
    pub parents_open: bool,
    pub gap: Unclear,
    pub parameters_open: bool,
}

fn ancestors(i: usize, graph: &Family, work: &Work) -> Result<BTreeSet<usize>, Reason> {
    let mut seen = BTreeSet::new();
    let mut next = vec![i];
    while let Some(k) = next.pop() {
        if seen.insert(k) {
            let parents = &graph.classes[k].parents;
            work.draw(1 + parents.len() as u64)?;
            next.extend(parents);
        }
    }
    seen.remove(&i);
    Ok(seen)
}

impl Totals {
    fn local(&mut self, own: &Declarations, links: &ClassLinks) {
        self.typed += links.typed.len() as u64;
        self.composed += links.fields;
        self.gap = self.gap.max(links.gap);
        self.parameters_open |= own.untyped;
        self.encapsulation
            .add(own.fields.hidden, own.fields.count());
        self.cohesion.add(
            own.occurrences,
            own.methods.count() * (1 + own.parameters.len() as u64),
        );
    }

    pub(super) fn collect(
        graph: &Family,
        decls: &[Declarations],
        links: &[ClassLinks],
        work: &Work,
    ) -> Result<Self, Reason> {
        if graph.missing {
            return Err(Reason::PartUnread);
        }
        let mut totals = Self {
            count: decls.len() as u64,
            ..Self::default()
        };
        let mut dynamic = BTreeSet::new();
        let mut sources = vec![0; decls.len()];
        let mut descendants = vec![0; decls.len()];
        let mut clients = HashSet::new();
        for (i, own) in decls.iter().enumerate() {
            let class = &graph.classes[i];
            if class.duplicate || own.methods.ambiguous || own.fields.ambiguous {
                return Err(Reason::UnclearLink);
            }
            totals.local(own, &links[i]);
            totals.parents_open |= class.depth.is_none();
            totals.hierarchies += u64::from(class.parents.is_empty() && !class.children.is_empty());
            dynamic.extend(own.abstract_names.iter().map(|&name| (i, name)));
            clients.extend(links[i].clients.iter().map(|&to| (i, to)));
        }
        for (i, own) in decls.iter().enumerate() {
            let mut methods = BTreeSet::new();
            let mut fields = BTreeSet::new();
            for parent in ancestors(i, graph, work)? {
                let base = &decls[parent];
                work.draw(1 + base.methods.count() + base.fields.count())?;
                totals.ancestors += 1;
                descendants[parent] += 1;
                totals.methods.visible_to_children += base.methods.protected;
                totals.fields.visible_to_children += base.fields.protected;
                clients.remove(&(i, parent));
                clients.remove(&(parent, i));
                methods.extend(base.methods.available.iter().copied());
                fields.extend(base.fields.available.iter().copied());
                dynamic.extend(
                    own.methods
                        .available
                        .intersection(&base.methods.available)
                        .map(|&name| (parent, name)),
                );
            }
            let inherited = methods.difference(&own.methods.own).count() as u64;
            let overrides = methods.intersection(&own.methods.available).count() as u64;
            sources[i] = own.methods.available.len() as u64 - overrides;
            totals.overrides += overrides;
            totals.methods.add(&own.methods, inherited);
            totals.fields.add(
                &own.fields,
                fields.difference(&own.fields.own).count() as u64,
            );
            totals
                .abstraction
                .add(inherited, inherited + own.methods.count());
        }
        totals.directed = clients.len() as u64;
        totals.polymorphic = dynamic.len() as u64;
        totals.opportunities = sources
            .into_iter()
            .zip(descendants)
            .map(|(new, n)| new * n)
            .sum();
        Ok(totals)
    }
}
