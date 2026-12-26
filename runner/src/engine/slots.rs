//! The `Slots` type.

/// The hash part of a table whose texts lie elsewhere: numbers by hash, with open addressing and
/// steps of one. The standard map would need the text as its key, and so a copy of each name.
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
                self.numbers[free] = next + 1;
                self.hashes.push(upper);
                next
            }
        }
    }

    /// The number whose text is equal.
    pub(crate) fn find(&self, hash: u64, is_equal: impl Fn(u32) -> bool) -> Option<u32> {
        if self.numbers.is_empty() {
            return None;
        }
        let mut place = self.first_place(upper(hash));
        loop {
            let number = self.numbers[place].checked_sub(1)?;
            if self.hashes[number as usize] == upper(hash) && is_equal(number) {
                return Some(number);
            }
            place = (place + 1) & (self.numbers.len() - 1);
        }
    }

    /// How many slots were looked at. A test uses it to show that the work stays linear.
    pub(crate) fn comparisons(&self) -> u64 {
        self.comparisons
    }

    fn first_place(&self, upper: u32) -> usize {
        upper as usize & (self.numbers.len() - 1)
    }

    /// The equal number, or the first free slot on the way to it.
    fn search(&mut self, upper: u32, is_equal: impl Fn(u32) -> bool) -> Result<u32, usize> {
        let mut place = self.first_place(upper);
        loop {
            self.comparisons += 1;
            let Some(number) = self.numbers[place].checked_sub(1) else {
                return Err(place);
            };
            if self.hashes[number as usize] == upper && is_equal(number) {
                return Ok(number);
            }
            place = (place + 1) & (self.numbers.len() - 1);
        }
    }

    fn grow(&mut self) {
        let size = (self.numbers.len() * 2).max(FEWEST);
        self.numbers.clear();
        self.numbers.resize(size, 0);
        for index in 0..self.hashes.len() {
            let mut place = self.first_place(self.hashes[index]);
            while self.numbers[place] != 0 {
                place = (place + 1) & (size - 1);
            }
            self.numbers[place] = u32::try_from(index + 1).unwrap_or(u32::MAX);
        }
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
