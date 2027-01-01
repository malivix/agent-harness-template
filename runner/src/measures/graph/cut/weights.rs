//! Count calls by site. The general use index instead has one entry for a
//! function and item, so it must neither replace nor repeat those calls.
use super::super::side::Side;
use crate::engine::answer::Reason;
use crate::engine::facts::{Link, RowRef};
use crate::engine::{Project, Work};
use std::collections::{HashMap, HashSet};

#[derive(Default)]
pub(super) struct Weight {
    pub(super) imports: u32,
    references: u32,
}

impl Weight {
    pub(super) fn cost(&self) -> u32 {
        self.references.max(self.imports)
    }

    fn add(&mut self) -> Result<(), Reason> {
        self.references = self.references.checked_add(1).ok_or(Reason::TooLarge)?;
        Ok(())
    }
}

pub(super) type Weights = HashMap<(u32, u32), Weight>;

pub(super) fn count(
    project: &Project,
    side: &Side<'_>,
    weights: &mut Weights,
    work: &Work,
) -> Result<(), Reason> {
    let members: HashSet<_> = weights.keys().map(|k| k.0).collect();
    let links = project.links(work)?;
    let uses = project.uses(work)?;
    let mut called = HashSet::new();
    for file in project.records() {
        let Some(from) = side.module(file.file).filter(|m| members.contains(m)) else {
            continue;
        };
        work.draw(1 + file.calls.len() as u64)?;
        for (row, call) in (0..).zip(&file.calls) {
            let at = RowRef {
                file: file.file,
                row,
            };
            match links.target(at) {
                Link::Doubtful { .. } | Link::Missing => return Err(Reason::UnclearLink),
                Link::Local | Link::Outside(_) => (),
                Link::Certain(item) => {
                    let Some(to) = side.module(item.file) else {
                        continue;
                    };
                    if let Some(weight) = weights.get_mut(&(from, to)) {
                        let caller = RowRef {
                            file: file.file,
                            row: call
                                .function
                                .map_or(u32::MAX, crate::engine::facts::RowId::row),
                        };
                        called.insert((caller, item));
                        weight.add()?;
                    }
                }
            }
        }
    }
    for file in project.records() {
        let Some(to) = side.module(file.file).filter(|m| members.contains(m)) else {
            continue;
        };
        work.draw(1 + file.items.len() as u64)?;
        for (row, _) in (0..).zip(&file.items) {
            let item = RowRef {
                file: file.file,
                row,
            };
            let Some((users, counts)) = uses.users(item) else {
                continue;
            };
            work.draw(1 + counts.certain + counts.doubtful)?;
            for (i, user) in (0_u64..).zip(users) {
                let Some(from) = side.module(user.file) else {
                    continue;
                };
                let Some(weight) = weights.get_mut(&(from, to)) else {
                    continue;
                };
                if called.contains(&(user, item)) {
                    continue;
                }
                if i >= counts.certain {
                    return Err(Reason::UnclearLink);
                }
                weight.add()?;
            }
        }
    }
    Ok(())
}
