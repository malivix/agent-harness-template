//! Compare edge offsets with complete walks in tiny graphs.
use super::{LIMIT, Numbering};
use crate::engine::{EdgeKind, FlowEdge, Work, facts::FactSet};

fn number(n: usize, pairs: &[(u32, u32)]) -> Numbering {
    let edges: Vec<_> = pairs
        .iter()
        .map(|&(from, to)| FlowEdge {
            from,
            to,
            kind: EdgeKind::Next,
        })
        .collect();
    Numbering::new(n, &edges, &Work::new(1_000_000, None, FactSet::default())).unwrap()
}

#[test]
fn parallel_edges_have_distinct_offsets_even_after_rejoining() {
    let graph = number(4, &[(0, 1), (0, 1), (1, 2), (1, 2), (2, 3)]);
    assert_eq!(graph.total, 4);
    for a in 0..2 {
        for b in 0..2 {
            assert_eq!(
                graph.walk(&[a, 2 + b, 4]).unwrap(),
                [2 * a as u64 + b as u64]
            );
        }
    }
}

#[test]
fn a_loop_edge_ends_one_segment_and_starts_the_next() {
    let graph = number(4, &[(0, 1), (1, 2), (1, 3), (2, 1)]);
    assert_eq!(graph.total, 4);
    assert_eq!(graph.walk(&[0, 2]).unwrap(), [1]);
    assert_eq!(graph.walk(&[0, 1, 3, 2]).unwrap(), [0, 3]);
    assert_eq!(graph.walk(&[0, 1, 3, 1, 3, 2]).unwrap(), [0, 2, 3]);
}

#[test]
fn an_invocation_starts_at_entry_and_must_follow_edges_to_exit() {
    let graph = number(4, &[(0, 1), (1, 2), (1, 3), (2, 1)]);
    for walk in [
        &[][..],
        &[0],
        &[2],
        &[0, 1, 3],
        &[0, 3, 2],
        &[0, 2, 2],
        &[0, 31],
    ] {
        assert!(graph.walk(walk).is_err(), "{walk:?}");
    }
}

#[test]
fn a_saturated_count_does_not_wrap_or_give_a_path_number() {
    let edges: Vec<_> = (0..65).flat_map(|i| [(i, i + 1); 2]).collect();
    let graph = number(66, &edges);
    assert_eq!(graph.total, LIMIT);
    assert_eq!(
        graph.walk(&(0..130).step_by(2).collect::<Vec<_>>()),
        Err(crate::engine::answer::Reason::TooLarge)
    );
}

#[test]
fn explicit_walks_in_small_acyclic_graphs_have_consecutive_numbers() {
    // All five adjacent edges plus each subset of the ten forward shortcuts.
    for mask in 0..1024_u32 {
        let mut edges = Vec::new();
        let mut bit = 1;
        for start in 0..5 {
            edges.push((start, start + 1));
            for end in start + 2..6 {
                if mask & bit != 0 {
                    edges.push((start, end));
                }
                bit <<= 1;
            }
        }
        let graph = number(6, &edges);
        let mut paths = vec![(0, Vec::new())];
        let mut seen = Vec::new();
        while let Some((at, walk)) = paths.pop() {
            if at == 5 {
                let code = graph.walk(&walk).unwrap();
                assert_eq!(code.len(), 1);
                seen.push(code[0]);
                continue;
            }
            for (i, &(from, to)) in edges.iter().enumerate() {
                if from == at {
                    let mut longer = walk.clone();
                    longer.push(i);
                    paths.push((to, longer));
                }
            }
        }
        seen.sort_unstable();
        assert_eq!(seen, (0..graph.total).collect::<Vec<_>>(), "{edges:?}");
    }
}

#[test]
fn separate_back_edges_ending_at_one_header_start_different_ranges() {
    let graph = number(5, &[(0, 1), (1, 2), (1, 3), (1, 4), (2, 1), (3, 1)]);
    assert_eq!(graph.total, 9);
    assert_eq!(graph.walk(&[0, 1, 4, 2, 5, 3]).unwrap(), [0, 4, 8]);
}
