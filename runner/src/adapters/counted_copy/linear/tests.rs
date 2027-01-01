//! Runs end on a taken jump. A call never continues the preceding call.
use super::triples;
use crate::engine::{EdgeKind, FlowEdge, Work, answer::Reason, facts::FactSet};

fn scores(order: &[usize], pairs: &[(u32, u32)], calls: &[&[usize]]) -> Result<(u32, u32), Reason> {
    let edges: Vec<_> = pairs
        .iter()
        .map(|&(from, to)| FlowEdge {
            from,
            to,
            kind: EdgeKind::Next,
        })
        .collect();
    let walks: Vec<_> = calls.iter().map(|c| c.to_vec()).collect();
    triples(
        order,
        &edges,
        &walks,
        &Work::new(1_000_000, None, FactSet::default()),
    )
}

#[test]
fn the_same_exit_can_follow_two_different_starts() {
    let graph = &[(0, 1), (1, 2), (1, 3), (2, 3), (3, 4)];
    assert_eq!(scores(&[1, 2, 3], graph, &[&[0, 1, 3, 4]]), Ok((1, 3)));
    assert_eq!(scores(&[1, 2, 3], graph, &[&[0, 2, 4]]), Ok((2, 3)));
    assert_eq!(
        scores(&[1, 2, 3], graph, &[&[0, 2, 4], &[0, 1, 3, 4]]),
        Ok((3, 3))
    );
}

#[test]
fn a_skip_in_a_loop_can_hide_the_later_jump() {
    // 1 tests the loop, 2 can skip 3, 4 jumps to 1, 5 returns.
    let graph = &[
        (0, 1),
        (1, 2),
        (1, 5),
        (2, 3),
        (2, 4),
        (3, 4),
        (4, 1),
        (5, 6),
    ];
    let order = &[1, 2, 3, 4, 5];
    // Possible triples 1-1-5, 1-2-4, 1-4-1, 4-4-1, 5-5-exit.
    assert_eq!(scores(order, graph, &[&[0, 1, 3, 5, 6, 2, 7]]), Ok((3, 5)));
    assert_eq!(scores(order, graph, &[&[0, 1, 4, 6, 2, 7]]), Ok((4, 5)));
    assert_eq!(
        scores(order, graph, &[&[0, 1, 3, 5, 6, 1, 4, 6, 2, 7]]),
        Ok((5, 5))
    );
}

#[test]
fn use_statement_order_instead_of_block_numbers() {
    let graph = &[(0, 3), (3, 1), (3, 2), (1, 2), (2, 4)];
    assert_eq!(scores(&[3, 1, 2], graph, &[&[0, 2, 4]]), Ok((2, 3)));
}
