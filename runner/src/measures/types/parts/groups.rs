//! Edges within one subject. Count each line just once in a connected group.
use super::super::connections::Components;
use crate::engine::answer::{LineRange, Reason};
use crate::engine::facts::{FileId, Link, NameId, RowRef};
use crate::engine::{Project, Work};
use std::collections::{BTreeMap, HashMap};

#[derive(Default)]
pub(super) struct Groups {
    lines: Vec<(FileId, LineRange)>,
    items: BTreeMap<RowRef, usize>,
    callers: BTreeMap<RowRef, usize>,
    fields: HashMap<NameId, usize>,
    edges: Vec<(usize, usize)>,
}

impl Groups {
    pub(super) fn add(&mut self, item: RowRef, lines: LineRange) {
        self.items.insert(item, self.lines.len());
        self.lines.push((item.file, lines));
    }
    pub(super) fn user(&mut self, function: RowRef, item: RowRef) {
        if let Some(&i) = self.items.get(&item) {
            self.callers.insert(function, i);
        }
    }
    pub(super) fn field(&mut self, name: NameId, item: RowRef) {
        let own = self.items[&item];
        if let Some(prior) = self.fields.insert(name, own) {
            self.edges.push((prior, own));
        }
    }
    pub(super) fn count(&self, project: &Project, work: &Work) -> Result<Option<u64>, Reason> {
        let mut sets = Components::new(self.lines.len());
        for &(i, j) in &self.edges {
            sets.join(i, j);
        }
        let links = project.links(work)?;
        for (&function, &i) in &self.callers {
            let sites = links.calls_of(function);
            work.draw(1 + sites.len() as u64)?;
            for &row in sites {
                let at = match links.target(RowRef {
                    file: function.file,
                    row,
                }) {
                    Link::Certain(at) => at,
                    Link::Outside(_) => continue,
                    Link::Doubtful { .. } | Link::Missing | Link::Local => return Ok(None),
                };
                if let Some(&j) = self.items.get(&at) {
                    sets.join(i, j);
                }
            }
        }
        let uses = project.uses(work)?;
        // A shared method name can have many candidates. Retain the
        // possible connections in linear space, even with repeated names.
        let mut maybe = Components::new(self.lines.len());
        for (&item, &i) in &self.items {
            let (users, count) = uses.users(item).ok_or(Reason::PartUnread)?;
            work.draw(1 + count.certain + count.doubtful)?;
            for (at, user) in (0_u64..).zip(users) {
                let Some(&j) = self.callers.get(&user) else {
                    continue;
                };
                if at < count.certain {
                    sets.join(i, j);
                } else {
                    maybe.join(i, j);
                }
            }
        }
        if (0..self.lines.len()).any(|i| sets.root(i) != sets.root(maybe.root(i))) {
            return Ok(None);
        }
        Ok(Some(self.large(sets)))
    }

    fn large(&self, mut sets: Components) -> u64 {
        let mut totals = vec![0_u64; self.lines.len()];
        let mut ends = HashMap::<_, u32>::new();
        // Declarations can share a line. Each file has its own line numbers.
        let mut ordered: Vec<_> = self.lines.iter().enumerate().collect();
        ordered.sort_unstable_by_key(|&(_, lines)| *lines);
        for (i, &(file, lines)) in ordered {
            let group = sets.root(i);
            let end = ends.entry((group, file)).or_default();
            let before = (*end).max(lines.first - 1);
            totals[group] += u64::from(lines.last.saturating_sub(before));
            *end = (*end).max(lines.last);
        }
        totals.into_iter().filter(|n| *n >= 30).count() as u64
    }
}
