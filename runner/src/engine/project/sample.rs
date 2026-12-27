//! Picks the functions that give the percentiles: those with the smallest hash of path and name.
//! So the sample is the same in each run and changes little with the project.

use std::collections::BinaryHeap;
use std::sync::atomic::{AtomicU64, Ordering};

use super::super::facts::{KeptFunction, RowRef};

/// A function that can be in the sample.
#[derive(Debug)]
pub(in crate::engine) struct Candidate {
    pub(in crate::engine) hash: u64,
    pub(in crate::engine) row: RowRef,
    /// `None` when it is kept anyway.
    pub(in crate::engine) function: Option<KeptFunction>,
}

impl Candidate {
    /// Two functions with one path and one name have one hash.
    fn key(&self) -> (u64, RowRef) {
        (self.hash, self.row)
    }
}

impl PartialEq for Candidate {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Candidate {}

impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.key().cmp(&other.key())
    }
}

/// The largest hash that can still be in the sample. It falls while the workers go on.
#[derive(Debug)]
pub(in crate::engine) struct SampleLimit(AtomicU64);

impl SampleLimit {
    /// Every hash fits.
    pub(in crate::engine) fn new() -> Self {
        Self(AtomicU64::new(u64::MAX))
    }

    /// False when enough smaller ones are known. A late answer costs only a copy.
    pub(in crate::engine) fn allows(&self, hash: u64) -> bool {
        hash <= self.0.load(Ordering::Relaxed)
    }
}

/// The best candidates of one worker, or of all.
#[derive(Debug)]
pub(in crate::engine) struct Sample {
    size: usize,
    /// The largest one is on top.
    best: BinaryHeap<Candidate>,
}

impl Sample {
    /// A sample of so many functions.
    pub(in crate::engine) fn new(size: usize) -> Self {
        Self {
            size,
            best: BinaryHeap::new(),
        }
    }

    /// Takes `candidate` when it is one of the best. `limit` falls when this worker alone has
    /// enough: no larger hash can be in the sample of all then.
    pub(in crate::engine) fn add(&mut self, candidate: Candidate, limit: &SampleLimit) {
        self.best.push(candidate);
        if self.best.len() > self.size {
            self.best.pop();
        }
        if self.best.len() == self.size
            && let Some(largest) = self.best.peek()
        {
            limit.0.fetch_min(largest.hash, Ordering::Relaxed);
        }
    }

    /// The candidates, in no order.
    pub(in crate::engine) fn into_best(self) -> Vec<Candidate> {
        self.best.into_vec()
    }
}

#[cfg(test)]
mod tests {
    use super::super::super::facts::FileId;
    use super::*;
    use crate::fixture::Random;

    #[test]
    fn parts_give_the_same_sample_as_one() {
        let mut random = Random::new(2);
        for size in [0, 1, 5, 500] {
            let hashes: Vec<u64> = (0..300).map(|_| random.next_number() % 200).collect();
            let limit = SampleLimit::new();
            let mut parts: Vec<Sample> = (0..3).map(|_| Sample::new(size)).collect();
            for (row, &hash) in (0..).zip(&hashes) {
                let row = RowRef {
                    file: FileId(0),
                    row,
                };
                if limit.allows(hash) {
                    let candidate = Candidate {
                        hash,
                        row,
                        function: None,
                    };
                    parts[row.row as usize % 3].add(candidate, &limit);
                }
            }
            let mut all = Sample::new(size);
            for candidate in parts.into_iter().flat_map(Sample::into_best) {
                all.add(candidate, &limit);
            }
            let mut found: Vec<_> = all.into_best().iter().map(Candidate::key).collect();
            found.sort_unstable();
            let rows = (0..).map(|row| RowRef {
                file: FileId(0),
                row,
            });
            let mut expected: Vec<_> = hashes.into_iter().zip(rows).collect();
            expected.sort_unstable();
            expected.truncate(size);
            assert_eq!(found, expected);
        }
    }
}
