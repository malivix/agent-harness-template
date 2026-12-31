//! Collapse cycles first. A group can lose its final caller even if the
//! functions inside it still call each other. A new caller keeps it alive.

use super::Side;
use crate::engine::answer::Reason;
use crate::engine::facts::RowRef;
use crate::engine::{Graph, Work};
use std::collections::{HashMap, HashSet};

struct Groups {
    of: Vec<(RowRef, u32)>,
    count: u32,
    callers: Graph,
    live: HashSet<u32>,
}

fn items<'a>(side: &'a Side<'_>) -> impl Iterator<Item = RowRef> + 'a {
    side.project.records().iter().flat_map(|file| {
        (0..).zip(&file.items).map(|(row, _)| RowRef {
            file: file.file,
            row,
        })
    })
}

impl Groups {
    fn new(head: &Side<'_>, work: &Work) -> Result<Self, Reason> {
        let numbers = head.project.uses(work)?.items();
        let id = |at| numbers.number(at).ok_or(Reason::PartUnread);
        let mut edges = Vec::new();
        for from in items(head) {
            work.draw(1)?;
            let Some(targets) = head.graph.next.get(&from) else {
                continue;
            };
            work.draw(targets.len() as u64)?;
            let caller = id(from)?;
            for &target in targets {
                edges.push((caller, id(target)?));
            }
        }
        let groups = Graph::from_edges(numbers.len(), &edges)?.components(work)?;
        let mut live = HashSet::new();
        let mut of = Vec::new();
        for at in items(head) {
            work.draw(1)?;
            let group = groups.of[id(at)? as usize];
            of.push((at, group));
            if head.graph.live(at) {
                live.insert(group);
            }
        }
        let mut users = Vec::new();
        for (user, target) in edges {
            work.draw(1)?;
            let from = groups.of[user as usize];
            let to = groups.of[target as usize];
            if from != to {
                users.push((to, from));
            }
        }
        Ok(Self {
            of,
            count: groups.count,
            callers: Graph::from_edges(groups.count, &users)?,
            live,
        })
    }

    /// Map the former edges to today's groups. The caller itself can have
    /// disappeared entirely. The old edge still counts in that case.
    fn formerly_used(
        &self,
        head: &Side<'_>,
        base: &Side<'_>,
        index: usize,
        work: &Work,
    ) -> Result<(HashSet<u32>, HashSet<RowRef>), Reason> {
        let mut new = HashSet::new();
        let mut earlier = HashMap::new();
        let mut used = HashSet::new();
        for &(now, group) in &self.of {
            work.draw(1)?;
            if self.live.contains(&group) {
                continue;
            }
            if let Some(old) = head.previous(base, index, now)? {
                earlier.insert(old, group);
                if base.graph.top.contains(&old) {
                    used.insert(group);
                }
            } else {
                new.insert(now);
            }
        }
        for caller in items(base) {
            work.draw(1)?;
            let Some(targets) = base.graph.next.get(&caller) else {
                continue;
            };
            work.draw(targets.len() as u64)?;
            let from = earlier.get(&caller);
            for target in targets {
                if let Some(&group) = earlier.get(target)
                    && Some(&group) != from
                {
                    used.insert(group);
                }
            }
        }
        Ok((used, new))
    }
}

pub(super) fn find(
    head: &Side<'_>,
    bases: &[Side<'_>],
    work: &Work,
) -> Result<HashSet<RowRef>, Reason> {
    let groups = Groups::new(head, work)?;
    let mut lost = HashSet::new();
    let mut added = HashSet::new();
    for (index, base) in bases.iter().enumerate() {
        let (used, new) = groups.formerly_used(head, base, index, work)?;
        added.extend(new);
        let mut gone = HashSet::new();
        // Component numbers decrease along each reference, so every caller
        // has already been decided by the time its callee is considered.
        for group in (0..groups.count).rev() {
            let users = groups.callers.targets(group);
            work.draw(1 + users.len() as u64)?;
            if !groups.live.contains(&group)
                && used.contains(&group)
                && users.iter().all(|id| gone.contains(id))
            {
                gone.insert(group);
            }
        }
        if index == 0 {
            lost = gone;
        } else {
            lost.retain(|id| gone.contains(id));
        }
    }
    work.draw(groups.of.len() as u64)?;
    Ok(groups
        .of
        .into_iter()
        .filter_map(|(at, id)| (lost.contains(&id) && !added.contains(&at)).then_some(at))
        .collect())
}
