//! How many nodes each node reaches.

use super::super::answer::Reason;
use super::super::{Components, Grouped, Work};
use super::cycles;

/// One column for each node, 2,048 at a time. The design allows 4,096 columns and 25 MiB for
/// 50,000 nodes. Half of it takes as many steps, and a row is four lines of the cache.
const WORDS: usize = 32;
const COLUMNS: u32 = 64 * 32;
/// The steps for joining two rows: one for each line of the cache.
const ROW_STEPS: u64 = 4;

type Row = [u64; WORDS];

/// The size of the table for `count` nodes without a cycle, which is the largest.
#[cfg(test)]
pub(super) fn table_bytes(count: u32) -> u64 {
    u64::from(count) * size_of::<Row>() as u64
}

/// The rows are cycles, and the columns are nodes in the order of their cycles. A cycle reaches
/// itself and all that its targets reach, and those have smaller numbers. So one walk over the
/// cycles in rising order fills a block of columns, and cycles before the block have no bit in it.
pub(super) fn counts(
    targets: &Grouped<u32>,
    cycles: &Components,
    work: &Work,
) -> Result<Vec<u32>, Reason> {
    let members = cycles::members(cycles);
    let links = links(targets, cycles, &members);
    // One less than the bits of the row, which has the node itself.
    let mut reach = vec![0_u32; cycles.count as usize];
    // The first block needs all rows, so the table never grows.
    let mut table: Vec<Row> = Vec::with_capacity(cycles.count as usize);
    for start in (0..targets.len()).step_by(COLUMNS as usize) {
        let first = first_below(&members, start);
        let rows = u64::from(cycles.count - first);
        work.draw(rows + ROW_STEPS.saturating_mul(rows + links.values().len() as u64))?;
        table.clear();
        for own in first..cycles.count {
            let mut row = [0; WORDS];
            for &other in links.of(own) {
                // Links rise, but those before `first` have nothing in this block.
                if let Some(done) = other.checked_sub(first) {
                    join(&mut row, &table[done as usize]);
                }
            }
            let nodes = members.rows(own);
            set_range(&mut row, nodes.start, nodes.end, start);
            reach[own as usize] += row.iter().map(|word| word.count_ones()).sum::<u32>();
            table.push(row);
        }
    }
    let of_node = cycles.of.iter().map(|&own| reach[own as usize] - 1);
    Ok(of_node.collect())
}

/// The first cycle with a node in the column `start` or after it.
fn first_below(members: &Grouped<u32>, start: u32) -> u32 {
    let (mut low, mut high) = (0, members.len());
    while low < high {
        let middle = low + (high - low) / 2;
        if members.rows(middle).end <= start {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    low
}

/// Which cycles each cycle leads to, each once and without itself.
fn links(targets: &Grouped<u32>, cycles: &Components, members: &Grouped<u32>) -> Grouped<u32> {
    let mut pairs: Vec<(u32, u32)> = Vec::new();
    // The last cycle that led to this one.
    let mut last = vec![u32::MAX; cycles.count as usize];
    for own in 0..cycles.count {
        for &target in members.of(own).iter().flat_map(|&node| targets.of(node)) {
            let other = cycles.of[target as usize];
            if other != own && last[other as usize] != own {
                last[other as usize] = own;
                pairs.push((own, other));
            }
        }
    }
    Grouped::new(cycles.count, &pairs)
}

fn join(row: &mut Row, other: &Row) {
    for (own, bits) in row.iter_mut().zip(other) {
        *own |= bits;
    }
}

/// Sets the columns from `first` up to `end` that lie in the block from `start`.
fn set_range(row: &mut Row, first: u32, end: u32, start: u32) {
    let first = first.max(start) - start;
    let end = end.min(start + COLUMNS).saturating_sub(start);
    for (word, low) in row.iter_mut().zip((0..COLUMNS).step_by(64)) {
        let from = first.clamp(low, low + 64) - low;
        let to = end.clamp(low, low + 64) - low;
        if from < to {
            *word |= (u64::MAX >> (64 - (to - from))) << from;
        }
    }
}
