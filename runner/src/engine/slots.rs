//! The `Slots` type.

/// The hash part of a table whose texts lie elsewhere: numbers by hash, with open addressing and
/// steps of one. The standard map would need the text as its key, and so a copy of each name.
///
/// A number that stands further from its own slot goes before one that stands nearer. So no text is
/// far away, whatever came first, and one that a file has a million times does not cost a long
/// search each time.
///
/// Who uses it gives a hash with a random start value and compares the text on each hit.
#[derive(Clone, Debug, Default)]
pub(crate) struct Slots {
    /// The number plus 1, or 0 for a free slot. The length is a power of two.
    numbers: Vec<u32>,
    /// The upper half of the hash of each number, by number. It saves most text comparisons and
    /// all new hashes when the table grows.
    hashes: Vec<u32>,
    comparisons: u64,
}

/// The fewest slots, and the most that [`Slots::clear`] keeps.
const FEWEST: usize = 64;
const MOST_KEPT: usize = 1 << 13;

impl Slots {
    /// Forgets all numbers.
    pub(crate) fn clear(&mut self) {
        self.hashes.clear();
        // Emptying the table of the largest file for each small one would cost more than reading.
        self.numbers.truncate(MOST_KEPT);
        self.numbers.fill(0);
    }

    /// The number whose text is equal, else `next`, which then belongs to this hash. Numbers must
    /// come without a hole: `next` is the count of the numbers so far.
    pub(crate) fn find_or_add(
        &mut self,
        hash: u64,
        next: u32,
        is_equal: impl Fn(u32) -> bool,
    ) -> u32 {
        // At most half full, so a search ends after a few steps.
        if (self.hashes.len() + 1) * 2 > self.numbers.len() {
            self.grow();
        }
        let upper = upper(hash);
        match self.search(upper, is_equal) {
            Ok(number) => number,
            Err(free) => {
                self.hashes.push(upper);
                self.place(next, free);
                next
            }
        }
    }

    /// The number whose text is equal.
    pub(crate) fn find(&self, hash: u64, is_equal: impl Fn(u32) -> bool) -> Option<u32> {
        if self.numbers.is_empty() {
            return None;
        }
        self.look(upper(hash), is_equal).0.ok()
    }

    /// How many slots were looked at. A test uses it to show that the work stays linear.
    pub(crate) fn comparisons(&self) -> u64 {
        self.comparisons
    }

    fn first_place(&self, upper: u32) -> usize {
        upper as usize & (self.numbers.len() - 1)
    }

    /// How far `place` is behind the slot that this hash asks for.
    fn distance(&self, upper: u32, place: usize) -> usize {
        place.wrapping_sub(upper as usize) & (self.numbers.len() - 1)
    }

    fn search(&mut self, upper: u32, is_equal: impl Fn(u32) -> bool) -> Result<u32, usize> {
        let (found, steps) = self.look(upper, is_equal);
        self.comparisons += steps;
        found
    }

    /// The equal number, or the slot where it belongs, and how many slots were looked at.
    fn look(&self, upper: u32, is_equal: impl Fn(u32) -> bool) -> (Result<u32, usize>, u64) {
        let mut place = self.first_place(upper);
        let (mut distance, mut steps) = (0, 0);
        loop {
            steps += 1;
            let Some(number) = self.numbers[place].checked_sub(1) else {
                return (Err(place), steps);
            };
            let other = self.hashes[number as usize];
            if other == upper && is_equal(number) {
                return (Ok(number), steps);
            }
            // The equal one would stand before a number that is nearer to its own slot.
            if self.distance(other, place) < distance {
                return (Err(place), steps);
            }
            place = (place + 1) & (self.numbers.len() - 1);
            distance += 1;
        }
    }

    /// Puts `number` at `place` or behind it, and moves on what is nearer to its own slot.
    fn place(&mut self, number: u32, mut place: usize) {
        let mut own = number + 1;
        loop {
            self.comparisons += 1;
            let there = self.numbers[place];
            if there == 0 {
                self.numbers[place] = own;
                return;
            }
            let distance = |entry: u32| self.distance(self.hashes[entry as usize - 1], place);
            if distance(there) < distance(own) {
                self.numbers[place] = own;
                own = there;
            }
            place = (place + 1) & (self.numbers.len() - 1);
        }
    }

    fn grow(&mut self) {
        let size = (self.numbers.len() * 2).max(FEWEST);
        self.numbers.clear();
        self.numbers.resize(size, 0);
        // Moving them is no new search, so it does not count as one.
        let comparisons = self.comparisons;
        for (number, index) in (0..).zip(0..self.hashes.len()) {
            self.place(number, self.first_place(self.hashes[index]));
        }
        self.comparisons = comparisons;
    }
}

fn upper(hash: u64) -> u32 {
    u32::try_from(hash >> 32).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::hash::{BuildHasher, RandomState};

    use super::*;
    use crate::fixture::Random;

    #[test]
    fn it_acts_like_the_standard_map() {
        let hasher = RandomState::new();
        let mut random = Random::new(3);
        let mut slots = Slots::default();
        for round in 0..3 {
            let mut texts: Vec<u32> = Vec::new();
            let mut slow: HashMap<u32, u32> = HashMap::new();
            for _ in 0..20_000 {
                let text = random.below(9_000);
                let hash = hasher.hash_one(text);
                let next = u32::try_from(texts.len()).unwrap();
                let is_equal = |number: u32| texts[number as usize] == text;
                assert_eq!(slots.find(hash, is_equal), slow.get(&text).copied());
                let found = slots.find_or_add(hash, next, is_equal);
                assert_eq!(found, *slow.entry(text).or_insert(next), "{round}");
                if found == next {
                    texts.push(text);
                }
            }
            slots.clear();
        }
        // 2.5 for each name is the limit of the design.
        assert!(slots.comparisons() < 3 * 20_000 * 5 / 2);
    }

    #[test]
    fn a_common_text_is_near_its_slot() {
        let mut random = Random::new(1);
        for _ in 0..200 {
            let mut slots = Slots::default();
            let hashes: Vec<u64> = (0..4_000).map(|_| random.next_number()).collect();
            for (number, &hash) in (0..).zip(&hashes) {
                slots.find_or_add(hash, number, |_| false);
            }
            let before = slots.comparisons();
            for _ in 0..100 {
                slots.find_or_add(hashes[7], 4_000, |number| number == 7);
            }
            assert!(slots.comparisons() - before <= 800);
        }
    }

    #[test]
    fn equal_hashes_do_not_mix_up_texts() {
        let mut slots = Slots::default();
        for number in 0..100 {
            assert_eq!(slots.find_or_add(5, number, |_| false), number);
        }
        assert_eq!(slots.find(5, |number| number == 70), Some(70));
        assert_eq!(slots.find(5, |_| false), None);
        assert_eq!(Slots::default().find(5, |_| true), None);
    }
}
