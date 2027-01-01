//! Compare consecutive edge pairs and maximal simple paths in complete calls.
use super::of;
use crate::engine::{EdgeKind, FlowEdge, Work, answer::Reason, facts::FactSet};

fn scores(n: usize, pairs: &[(u32, u32)], calls: &[&[usize]]) -> Result<[(u32, u32); 2], Reason> {
    let edges: Vec<_> = pairs
        .iter()
        .map(|&(from, to)| FlowEdge {
            from,
            to,
            kind: EdgeKind::Next,
        })
        .collect();
    let walks: Vec<_> = calls.iter().map(|c| c.to_vec()).collect();
    of(
        n,
        &edges,
        &walks,
        &Work::new(1_000_000, None, FactSet::default()),
    )
}

#[test]
fn closing_a_loop_does_not_cover_both_rotations() {
    let graph = &[(0, 1), (1, 2), (1, 3), (2, 1)];
    // 0-1-3, 0-1-2, 2-1-3 and cycles 1-2-1 and 2-1-2.
    assert_eq!(scores(4, graph, &[&[0, 1, 3, 2]]), Ok([(3, 5), (3, 5)]));
    assert_eq!(
        scores(4, graph, &[&[0, 2], &[0, 1, 3, 1, 3, 2]]),
        Ok([(5, 5), (5, 5)])
    );
}

#[test]
fn no_pair_may_span_separate_calls() {
    let graph = &[(0, 1), (1, 2), (1, 3), (2, 1)];
    assert_eq!(
        scores(4, graph, &[&[0, 1, 3, 2], &[0, 1, 3, 2]]),
        Ok([(3, 5), (3, 5)])
    );
}

#[test]
fn a_self_loop_is_prime_but_taking_it_once_misses_a_pair() {
    let graph = &[(0, 1), (1, 1), (1, 2)];
    assert_eq!(scores(3, graph, &[&[0, 1, 2]]), Ok([(1, 2), (2, 4)]));
    assert_eq!(
        scores(3, graph, &[&[0, 2], &[0, 1, 1, 2]]),
        Ok([(2, 2), (4, 4)])
    );
}

#[test]
fn sixty_four_paths_are_counted_but_the_next_one_leaves_a_gap() {
    let pairs: Vec<_> = (0..7).flat_map(|i| [(i, i + 1); 2]).collect();
    assert_eq!(
        scores(7, &pairs[..12], &[&[0, 2, 4, 6, 8, 10]]),
        Ok([(1, 64), (5, 20)])
    );
    assert_eq!(
        scores(8, &pairs, &[&[0, 2, 4, 6, 8, 10, 12]]),
        Err(Reason::TooLarge)
    );
}

// Independent oracle for tiny graphs: enumerate every simple walk and
// remove proper subpaths by direct slice comparison.
fn maximal(edges: &[FlowEdge]) -> Vec<Vec<usize>> {
    let mut pending: Vec<_> = (0..5).map(|start| (vec![start], Vec::new())).collect();
    let mut all = Vec::new();
    while let Some((blocks, path)) = pending.pop() {
        let end = *blocks.last().unwrap();
        if path.is_empty() || end != blocks[0] {
            for (i, e) in edges.iter().enumerate() {
                if e.from == end && (e.to == blocks[0] || !blocks.contains(&e.to)) {
                    let mut longer = path.clone();
                    longer.push(i);
                    let mut next = blocks.clone();
                    next.push(e.to);
                    pending.push((next, longer));
                }
            }
        }
        if !path.is_empty() {
            all.push(path);
        }
    }
    let is_maximal = |path: &&Vec<usize>| {
        !all.iter().any(|other| {
            other.len() > path.len() && other.windows(path.len()).any(|part| part == *path)
        })
    };
    let mut expected: Vec<_> = all.iter().filter(is_maximal).cloned().collect();
    expected.sort_unstable();
    expected
}

#[test]
fn no_prime_walk_is_a_proper_subpath() {
    let mut checked = 0;
    for mask in 0..512 {
        let mut edges = Vec::new();
        let mut add = |from, to| {
            edges.push(FlowEdge {
                from,
                to,
                kind: EdgeKind::Next,
            });
        };
        add(0, 1);
        for i in 0..9 {
            if mask & (1 << i) != 0 {
                add(1 + i / 3, 1 + i % 3);
            }
        }
        add(3, 4);
        let Ok(graph) = super::Graph::new(5, &edges) else {
            continue;
        };
        let work = Work::new(1_000_000, None, FactSet::default());
        let mut actual = graph.paths(&work).unwrap();
        actual.sort_unstable();
        assert_eq!(actual, maximal(&edges), "{mask}");
        checked += 1;
    }
    assert!(checked >= 100);
}
