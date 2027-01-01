//! The `BitSet` type.

/// A set of small numbers, one bit for each: files in scope, items of a request, or definitions
/// that reach a block. It grows on demand. Sets with the same members are equal, whatever their
/// length.
#[derive(Clone, Debug, Default)]
pub struct BitSet {
    words: Vec<u64>,
}

/// The word and the mask of `number`.
fn place(number: u32) -> (usize, u64) {
    ((number / 64) as usize, 1 << (number % 64))
}

impl BitSet {
    /// An empty set with room for the numbers below `count`.
    #[must_use]
    pub fn with_room(count: u32) -> Self {
        Self {
            words: vec![0; count.div_ceil(64) as usize],
        }
    }

    /// Adds `number`. True when it was not there.
    pub fn insert(&mut self, number: u32) -> bool {
        let (word, mask) = place(number);
        if word >= self.words.len() {
            self.words.resize(word + 1, 0);
        }
        let is_new = self.words[word] & mask == 0;
        self.words[word] |= mask;
        is_new
    }

    /// Takes `number` out.
    pub fn remove(&mut self, number: u32) {
        let (word, mask) = place(number);
        if let Some(bits) = self.words.get_mut(word) {
            *bits &= !mask;
        }
    }

    /// True when `number` is in the set.
    #[must_use]
    pub fn contains(&self, number: u32) -> bool {
        let (word, mask) = place(number);
        self.words.get(word).is_some_and(|bits| bits & mask != 0)
    }

    /// True for a set without members.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.words.iter().all(|&bits| bits == 0)
    }

    /// How many members it has.
    #[must_use]
    pub fn len(&self) -> u64 {
        self.words
            .iter()
            .map(|bits| u64::from(bits.count_ones()))
            .sum()
    }

    /// True if the two sets have at least one member in common.
    #[must_use]
    pub(crate) fn intersects(&self, other: &Self) -> bool {
        self.words.iter().zip(&other.words).any(|(a, b)| a & b != 0)
    }

    /// True when `other` has every member of this set.
    #[must_use]
    pub fn is_subset(&self, other: &Self) -> bool {
        self.words.iter().enumerate().all(|(index, bits)| {
            let others = other.words.get(index).copied().unwrap_or(0);
            bits & !others == 0
        })
    }

    /// Adds every member of `other`. True when the set grew, so a loop knows when to stop.
    pub fn add_all(&mut self, other: &Self) -> bool {
        if other.words.len() > self.words.len() {
            self.words.resize(other.words.len(), 0);
        }
        let mut grew = false;
        for (own, bits) in self.words.iter_mut().zip(&other.words) {
            grew |= bits & !*own != 0;
            *own |= bits;
        }
        grew
    }

    /// The members, rising.
    pub fn iter(&self) -> impl Iterator<Item = u32> + '_ {
        (0_u32..).zip(&self.words).flat_map(|(index, &bits)| {
            let mut left = bits;
            std::iter::from_fn(move || {
                let bit = left.trailing_zeros();
                // Clears the lowest bit. Nothing is left of 0.
                left &= left.checked_sub(1)?;
                Some(index * 64 + bit)
            })
        })
    }
}

impl PartialEq for BitSet {
    fn eq(&self, other: &Self) -> bool {
        self.is_subset(other) && other.is_subset(self)
    }
}

impl Eq for BitSet {}

impl FromIterator<u32> for BitSet {
    fn from_iter<I: IntoIterator<Item = u32>>(numbers: I) -> Self {
        let mut set = Self::default();
        for number in numbers {
            set.insert(number);
        }
        set
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::fixture::Random;

    fn both(random: &mut Random) -> (BitSet, BTreeSet<u32>) {
        let numbers: Vec<u32> = (0..random.below(40)).map(|_| random.below(200)).collect();
        (
            numbers.iter().copied().collect(),
            numbers.into_iter().collect(),
        )
    }

    #[test]
    fn it_acts_like_the_standard_set() {
        let mut random = Random::new(1);
        for _ in 0..2_000 {
            let (mut set, mut slow) = both(&mut random);
            let (other, other_slow) = both(&mut random);
            assert_eq!(set.is_subset(&other), slow.is_subset(&other_slow));
            assert_eq!(set == other, slow == other_slow);
            assert_eq!(set.add_all(&other), !other_slow.is_subset(&slow));
            slow.extend(&other_slow);
            let number = random.below(300);
            assert_eq!(set.contains(number), slow.contains(&number));
            assert_eq!(set.insert(number), slow.insert(number));
            let gone = random.below(300);
            set.remove(gone);
            slow.remove(&gone);
            assert!(set.iter().eq(slow.iter().copied()));
            assert_eq!(set.len(), slow.len() as u64);
            assert_eq!(set.is_empty(), slow.is_empty());
        }
    }

    #[test]
    fn length_does_not_matter_for_equality() {
        assert_eq!(BitSet::with_room(1_000), BitSet::default());
        assert_eq!([63, 64].into_iter().collect::<BitSet>().len(), 2);
    }
}
