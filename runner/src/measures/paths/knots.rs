//! Count strict crossings in source order without enumerating pairs.
use super::{
    MeasureId,
    flow_site::ranked::{Metric, function},
};
use crate::engine::answer::{Reason, Value};
use crate::engine::facts::{Operator, RowRef, TokenKind};
use crate::engine::{Project, Work};

pub(super) struct Knots(u64);

impl Metric for Knots {
    fn value(&self, _row: MeasureId) -> Value {
        Value::count(self.0)
    }
    fn detail(&self, _row: MeasureId) -> Option<String> {
        None
    }
}

pub(super) fn count(project: &Project, row: RowRef, work: &Work) -> Result<Knots, Reason> {
    let graph = project.flow(row, work)?;
    let n = graph.jumps.len() as u64;
    if n < 2 {
        return Ok(Knots(0));
    }
    let tokens = &function(project, row, work)?.tokens;
    work.draw(
        n * (8 + 6 * u64::from(n.ilog2()) + 2 * u64::from(tokens.line_starts.len().max(1).ilog2())),
    )?;
    // A block can end before a virtual semicolon or several dedents.
    // Resolve shared targets once, even with many breaks from one loop.
    work.draw(tokens.kind.len() as u64)?;
    let mut next = vec![0; tokens.kind.len()];
    let mut line_after = 1;
    let mut target = None;
    for (i, &kind) in tokens.kind.iter().enumerate().rev() {
        let separator = matches!(
            kind,
            TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent | TokenKind::End
        ) || (kind == TokenKind::Operator
            && Operator::from_code(tokens.value[i]) == Some(Operator::Semicolon));
        if !separator {
            if target.is_none() {
                line_after = tokens.line_of(tokens.start[i]).saturating_add(1);
            }
            target = Some(i);
        }
        next[i] = target.unwrap_or(tokens.kind.len());
    }
    let line = |token: u32| -> Result<u32, Reason> {
        let index = *next.get(token as usize).ok_or(Reason::UnknownForm)?;
        Ok(tokens
            .start
            .get(index)
            .map_or(line_after, |&byte| tokens.line_of(byte)))
    };
    let mut jumps = Vec::with_capacity(graph.jumps.len());
    for &(from, to) in &graph.jumps {
        let (a, b) = (line(from)?, line(to)?);
        if a != b {
            jumps.push((a.min(b), a.max(b)));
        }
    }
    Ok(Knots(crossings(&mut jumps)))
}

// The Fenwick tree stores counts of earlier right endpoints, including
// multiplicities. Read a whole group before inserting it so tied left
// endpoints cannot count each other.
fn crossings(jumps: &mut [(u32, u32)]) -> u64 {
    jumps.sort_unstable();
    let mut ends: Vec<_> = jumps.iter().map(|&(_, end)| end).collect();
    ends.sort_unstable();
    ends.dedup();
    let mut tree = vec![0_u64; ends.len() + 1];
    let mut total = 0;
    for group in jumps.chunk_by(|a, b| a.0 == b.0) {
        let lo = ends.partition_point(|&x| x <= group[0].0);
        for &(_, end) in group {
            let hi = ends.partition_point(|&x| x < end);
            total += prefix(&tree, hi) - prefix(&tree, lo);
        }
        for &(_, end) in group {
            let mut i = 1 + ends.partition_point(|&x| x < end);
            while i < tree.len() {
                tree[i] += 1;
                i += i.isolate_lowest_one();
            }
        }
    }
    total
}

fn prefix(tree: &[u64], mut i: usize) -> u64 {
    let mut sum = 0;
    while i != 0 {
        sum += tree[i];
        i &= i - 1;
    }
    sum
}

#[test]
fn sweep_agrees_with_strict_pair_comparison_including_ties() {
    fn direct(jumps: &[(u32, u32)]) -> u64 {
        let mut expected = 0;
        for &(a, b) in jumps {
            for &(c, d) in jumps {
                expected += u64::from(a < c && c < b && b < d);
            }
        }
        expected
    }
    let options: Vec<_> = (0..6)
        .flat_map(|a| (a + 1..7).map(move |b| (a, b)))
        .collect();
    for &one in &options {
        for &two in &options {
            for &three in &options {
                let mut jumps = [one, two, three];
                let expected = direct(&jumps);
                assert_eq!(crossings(&mut jumps), expected, "{jumps:?}");
            }
        }
    }
}
