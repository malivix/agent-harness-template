//! Count pairs without storing a potentially quadratic set of them.
use super::blocks::blocks;
use crate::engine::answer::Reason;
use crate::engine::facts::RowRef;
use crate::engine::{Project, Work};
use std::collections::{BTreeMap, HashMap};

#[derive(Clone, Copy, Default)]
pub(super) struct Counts {
    pub(super) pairs: u64,
    pub(super) outside: u64,
    pub(super) edges: u64,
}

pub(super) fn count(project: &Project, at: RowRef, work: &Work) -> Result<Counts, Reason> {
    let flow = project.flow(at, work)?;
    let uses = project.def_use(at, work)?;
    let blocks = blocks(flow, work)?;
    work.draw(4 * uses.definitions.len() as u64 + 4 * uses.reads.len() as u64)?;
    let mut by_name = HashMap::<_, Vec<_>>::new();
    for (index, d) in (0_u32..).zip(&uses.definitions) {
        if let Some(group) = blocks.group[d.block as usize] {
            by_name.entry(d.variable).or_default().push((index, group));
        }
    }
    // Multiple reads of one local in the same solver block share a reaching set.
    let mut groups = vec![BTreeMap::new(); flow.blocks.len()];
    for read in &uses.reads {
        if let Some(group) = blocks.group[read.block as usize] {
            if read.is_captured {
                return Err(Reason::UnknownForm);
            }
            *groups[group]
                .entry((read.block, read.variable))
                .or_insert(0_u64) += 1;
        }
    }
    let mut seen = vec![None; uses.definitions.len()];
    let mut result = Counts {
        edges: blocks.edges,
        ..Counts::default()
    };
    for (group, reads) in groups.into_iter().enumerate() {
        for ((block, variable), times) in reads {
            let definitions = by_name.get(&variable).ok_or(Reason::UnknownForm)?;
            work.draw(definitions.len() as u64)?;
            let reaching = &uses.reaching[block as usize];
            let mut found = false;
            for &(id, origin) in definitions {
                if !reaching.contains(id) {
                    continue;
                }
                found = true;
                result.pairs += times;
                if origin != group && seen[id as usize] != Some(group) {
                    seen[id as usize] = Some(group);
                    result.outside += 1;
                }
            }
            if !found {
                return Err(Reason::UnknownForm);
            }
        }
    }
    Ok(result)
}
