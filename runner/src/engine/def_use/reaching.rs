//! The definitions that reach each block.

use super::super::answer::Reason;
use super::super::{BitSet, FlowGraph, Grouped, Work};

/// One definition, as far as this step asks.
#[derive(Clone, Copy, Debug)]
pub(super) struct Writes {
    pub(super) block: u32,
    pub(super) variable: u32,
    /// Earlier values are gone behind it.
    pub(super) takes: bool,
}

/// What is solved at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Share {
    /// The variables with few definitions.
    Small,
    /// This variable.
    One(u32),
}

/// A variable with fewer definitions is never solved alone.
const FEW: usize = 16;

/// For each block the definitions that reach its start. They are sorted by block.
///
/// A set can only drop one member at a time. A variable with more definitions than a set has words
/// is therefore solved alone: there a write drops the whole set. At most 64 are so large.
pub(super) fn reaching(
    flow: &FlowGraph,
    definitions: &[Writes],
    variables: usize,
    work: &Work,
) -> Result<Vec<BitSet>, Reason> {
    let count = number(flow.blocks.len());
    let total = number(definitions.len());
    work.draw(u64::from(count) + u64::from(total) * 2 + variables as u64)?;
    let ways = flow.edges.iter().map(|edge| (edge.from, edge.to));
    let ways: Vec<(u32, u32)> = ways.collect();
    let rows = (0..).zip(definitions);
    let of_variable: Vec<(u32, u32)> = rows.map(|(row, own)| (own.variable, row)).collect();
    let by_block: Vec<(u32, u32)> = (0..)
        .zip(definitions)
        .map(|(row, own)| (own.block, row))
        .collect();
    let solver = Solver {
        definitions,
        targets: Grouped::new(count, &ways),
        of_variable: Grouped::new(number(variables), &of_variable),
        of_block: Grouped::new(count, &by_block),
        words: total.div_ceil(64),
        work,
    };
    let mut found = solver.solve(Share::Small)?;
    let mut width = solver.words_of(Share::Small);
    for variable in (0..number(variables)).filter(|&own| solver.is_large(own)) {
        let mut part = solver.solve(Share::One(variable))?;
        let own_width = solver.words_of(Share::One(variable));
        if own_width > width {
            // Only the shorter sets are walked.
            std::mem::swap(&mut found, &mut part);
        }
        work.draw(u64::from(count) * (1 + own_width.min(width)))?;
        for (all, own) in found.iter_mut().zip(&part) {
            all.add_all(own);
        }
        width = width.max(own_width);
    }
    Ok(found)
}

struct Solver<'a> {
    definitions: &'a [Writes],
    targets: Grouped<u32>,
    of_variable: Grouped<u32>,
    of_block: Grouped<u32>,
    words: u32,
    work: &'a Work,
}

impl Solver<'_> {
    fn is_large(&self, variable: u32) -> bool {
        self.of_variable.of(variable).len() > FEW.max(self.words as usize)
    }

    /// How many words a set of this share can have. A set ends at its last member.
    fn words_of(&self, share: Share) -> u64 {
        let last = match share {
            Share::Small => (0..self.of_variable.len())
                .filter(|&variable| !self.is_large(variable))
                .filter_map(|variable| self.of_variable.of(variable).last())
                .max(),
            Share::One(variable) => self.of_variable.of(variable).last(),
        };
        last.map_or(0, |&row| words_to(row))
    }

    /// The blocks have the order of the text, so nearly all ways lead forward: one pass, and one
    /// more for each loop around.
    fn solve(&self, share: Share) -> Result<Vec<BitSet>, Reason> {
        let count = self.targets.len();
        let mut found = vec![Reached::default(); count as usize];
        let mut waits = vec![true; count as usize];
        let mut has_more = true;
        while has_more {
            has_more = false;
            self.work.draw(u64::from(count))?;
            for block in 0..count {
                if std::mem::take(&mut waits[block as usize]) {
                    has_more |= self.pass_on(block, share, &mut found, &mut waits)?;
                }
            }
        }
        Ok(found.into_iter().map(|own| own.rows).collect())
    }

    /// Gives what is there at the end of `block` to the blocks behind it. True when one of them
    /// has had its turn in this pass already.
    fn pass_on(
        &self,
        block: u32,
        share: Share,
        found: &mut [Reached],
        waits: &mut [bool],
    ) -> Result<bool, Reason> {
        // Taken out for a moment, because a way can lead back to its own block.
        let mut start = std::mem::take(&mut found[block as usize]);
        let changed = self.behind(block, &start, share)?;
        let end = changed.as_ref().unwrap_or(&start);
        let targets = self.targets.of(block);
        self.work.draw(1 + targets.len() as u64 * end.words)?;
        let mut has_more = false;
        for &target in targets.iter().filter(|&&target| target != block) {
            let grew = found[target as usize].add_all(end);
            waits[target as usize] |= grew;
            has_more |= grew && target < block;
        }
        if let Some(own_end) = changed.filter(|_| targets.contains(&block)) {
            let grew = start.add_all(&own_end);
            waits[block as usize] = grew;
            has_more |= grew;
        }
        found[block as usize] = start;
        Ok(has_more)
    }

    /// What is there at the end of a block, when it is not the same as at the start.
    fn behind(&self, block: u32, start: &Reached, share: Share) -> Result<Option<Reached>, Reason> {
        let rows = self.of_block.of(block);
        self.work.draw(rows.len() as u64)?;
        let is_mine = |&&row: &&u32| {
            let variable = self.definitions[row as usize].variable;
            match share {
                Share::Small => !self.is_large(variable),
                Share::One(own) => own == variable,
            }
        };
        let mut set: Option<Reached> = None;
        for &row in rows.iter().filter(is_mine) {
            let own = self.definitions[row as usize];
            if own.takes && share != Share::Small {
                set = Some(Reached::default());
            }
            if set.is_none() {
                self.work.draw(start.words)?;
            }
            let changed = set.get_or_insert_with(|| start.clone());
            if own.takes && share == Share::Small {
                let others = self.of_variable.of(own.variable);
                self.work.draw(others.len() as u64)?;
                for &other in others {
                    changed.rows.remove(other);
                }
            }
            changed.rows.insert(row);
            changed.words = changed.words.max(words_to(row));
        }
        Ok(set)
    }
}

/// The definitions that reach a place.
#[derive(Clone, Debug, Default)]
struct Reached {
    rows: BitSet,
    /// How many words that set has. It ends at the last row that was ever in it.
    words: u64,
}

impl Reached {
    fn add_all(&mut self, other: &Self) -> bool {
        self.words = self.words.max(other.words);
        self.rows.add_all(&other.rows)
    }
}

fn words_to(row: u32) -> u64 {
    u64::from(row / 64) + 1
}

fn number(count: usize) -> u32 {
    u32::try_from(count).unwrap_or(u32::MAX)
}
