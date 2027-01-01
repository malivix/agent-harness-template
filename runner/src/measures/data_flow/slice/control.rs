//! A condition governs the blocks reached from only some of its exits.
use crate::engine::Work;
use crate::engine::answer::Reason;

// Reverse postorder from the exit of the original graph, following
// incoming edges. All blocks must have a way out.
fn order(next: &[Vec<usize>]) -> Result<Vec<usize>, Reason> {
    let mut back = vec![Vec::new(); next.len()];
    for (i, edges) in next.iter().enumerate() {
        for &to in edges {
            back[to].push(i);
        }
    }
    let exit = next.len().checked_sub(1).ok_or(Reason::UnknownForm)?;
    let mut stack = vec![(exit, false)];
    let mut seen = vec![false; next.len()];
    let mut result = Vec::new();
    while let Some((at, done)) = stack.pop() {
        if done {
            result.push(at);
        } else if !std::mem::replace(&mut seen[at], true) {
            stack.push((at, true));
            stack.extend(back[at].iter().map(|&from| (from, false)));
        }
    }
    if result.len() != next.len() {
        return Err(Reason::UnknownForm);
    }
    result.reverse();
    Ok(result)
}

fn common(
    mut a: usize,
    mut b: usize,
    rank: &[usize],
    parent: &[usize],
    work: &Work,
) -> Result<usize, Reason> {
    while a != b {
        work.draw(1)?;
        if rank[a] > rank[b] {
            a = parent[a];
        } else {
            b = parent[b];
        }
    }
    Ok(a)
}

pub(in crate::measures::data_flow) fn parents(
    next: &[Vec<usize>],
    work: &Work,
) -> Result<Vec<usize>, Reason> {
    let order = order(next)?;
    let mut rank = vec![0; next.len()];
    for (i, &at) in order.iter().enumerate() {
        rank[at] = i;
    }
    let mut parent = vec![usize::MAX; next.len()];
    parent[order[0]] = order[0];
    let mut changed = true;
    while changed {
        changed = false;
        for &i in &order[1..] {
            work.draw(1 + next[i].len() as u64)?;
            let mut known = next[i].iter().copied().filter(|&n| parent[n] != usize::MAX);
            let mut at = known.next().ok_or(Reason::UnknownForm)?;
            for other in known {
                at = common(at, other, &rank, &parent, work)?;
            }
            if parent[i] != at {
                changed = true;
                parent[i] = at;
            }
        }
    }
    Ok(parent)
}

pub(super) fn guards(next: &[Vec<usize>], work: &Work) -> Result<Vec<Vec<usize>>, Reason> {
    work.draw(5 * next.len() as u64 + 3 * next.iter().map(|v| v.len() as u64).sum::<u64>())?;
    let parent = parents(next, work)?;
    let mut guards = vec![Vec::new(); next.len()];
    for (at, edges) in next.iter().enumerate() {
        if edges.len() < 2 {
            continue;
        }
        for &to in edges {
            let mut walk = to;
            while walk != parent[at] {
                work.draw(1)?;
                guards[walk].push(at);
                walk = parent[walk];
            }
        }
    }
    Ok(guards)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::facts::FactSet;
    // Independent definition. Does removing a block prevent exit?
    fn must(next: &[Vec<usize>], start: usize, removed: usize) -> bool {
        let mut seen = vec![false; next.len()];
        seen[removed] = true;
        let mut todo = vec![start];
        while let Some(at) = todo.pop() {
            if std::mem::replace(&mut seen[at], true) {
                continue;
            }
            if at + 1 == next.len() {
                return false;
            }
            todo.extend(next[at].iter().copied());
        }
        true
    }

    #[test]
    fn control_matches_removing_one_block_from_small_graphs() {
        let work = Work::new(u64::MAX, None, FactSet::ALL);
        for mask in 0..4096 {
            let mut next = vec![vec![]; 5];
            for (i, edges) in next.iter_mut().take(4).enumerate() {
                edges.push(i + 1);
                let extra = (0..3).filter(|k| mask & (1 << (3 * i + k)) != 0);
                edges.extend(extra.map(|k| (i + 2 + k) % 5));
            }
            let got = guards(&next, &work).unwrap();
            for (at, found) in got.iter().enumerate() {
                for (i, exits) in next.iter().enumerate() {
                    let expected = exits.iter().any(|&to| must(&next, to, at))
                        && exits.iter().any(|&to| !must(&next, to, at));
                    assert_eq!(
                        found.contains(&i),
                        expected,
                        "{next:?}, block {at}, guard {i}"
                    );
                }
            }
        }
    }
}
