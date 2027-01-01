//! Both reductions start with the live part of the graph. Essential
//! complexity retains parallel edges. Design complexity only needs sets.
use crate::engine::answer::Reason;

pub(super) fn prepare<L: Default>(
    next: &mut [L],
    previous: &mut [L],
    visit: impl Fn(&L, &mut Vec<usize>),
    retain: impl Fn(&mut L, &[bool]),
) -> Result<Vec<usize>, Reason> {
    let exit = next.len().checked_sub(1).ok_or(Reason::UnknownForm)?;
    let live = reach(0, next, &visit);
    let ends = reach(exit, previous, &visit);
    let mut pending = Vec::new();
    for (at, row) in next.iter_mut().enumerate() {
        if !live[at] {
            *row = L::default();
            continue;
        }
        if !ends[at] {
            return Err(Reason::UnknownForm);
        }
        pending.push(at);
        retain(&mut previous[at], &live);
    }
    Ok(pending)
}

fn reach<L>(start: usize, links: &[L], visit: &impl Fn(&L, &mut Vec<usize>)) -> Vec<bool> {
    let mut seen = vec![false; links.len()];
    let mut pending = vec![start];
    while let Some(at) = pending.pop() {
        if !std::mem::replace(&mut seen[at], true) {
            visit(&links[at], &mut pending);
        }
    }
    seen
}
