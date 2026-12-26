//! The `Grouped` type.

use super::facts::Rows;

/// Lists of values, one for each small number, side by side in one allocation: the targets of a
/// node, or the uses of a name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grouped<T> {
    /// Where each list starts, then the end of the last.
    starts: Vec<u32>,
    values: Vec<T>,
}

impl<T: Copy> Grouped<T> {
    /// Puts each value into the list of its number, in the order given. Numbers of `count` and
    /// above are dropped, and so is what does not fit into 32 bits. It takes two passes and no
    /// sort.
    #[must_use]
    pub fn new(count: u32, pairs: &[(u32, T)]) -> Self {
        Self::of_runs(count, &[pairs])
    }

    /// As [`Grouped::new`], for pairs in several lists.
    #[must_use]
    pub fn of_runs(count: u32, runs: &[&[(u32, T)]]) -> Self {
        let lists = count as usize;
        let length: usize = runs.iter().map(|run| run.len()).sum();
        let runs = if u32::try_from(length).is_ok() {
            runs
        } else {
            &[]
        };
        let pairs = || runs.iter().copied().flatten();
        let mut starts = vec![0_u32; lists + 1];
        for &(number, _) in pairs() {
            if let Some(size) = starts.get_mut(number as usize + 1) {
                *size += 1;
            }
        }
        let mut total = 0;
        for start in &mut starts {
            total += *start;
            *start = total;
        }
        let Some(&(_, any)) = pairs().next() else {
            return Self {
                starts,
                values: Vec::new(),
            };
        };
        let mut next = starts.clone();
        let mut values = vec![any; total as usize];
        for &(number, value) in pairs().filter(|(number, _)| *number < count) {
            let place = &mut next[number as usize];
            values[*place as usize] = value;
            *place += 1;
        }
        Self { starts, values }
    }

    /// The list of `number`. Empty for an unknown one.
    #[must_use]
    pub fn of(&self, number: u32) -> &[T] {
        self.rows(number).of(&self.values)
    }

    /// Where the list of `number` stands in [`Grouped::values`].
    #[must_use]
    pub fn rows(&self, number: u32) -> Rows {
        let index = number as usize;
        match (self.starts.get(index), self.starts.get(index + 1)) {
            (Some(&start), Some(&end)) => Rows { start, end },
            _ => Rows::default(),
        }
    }

    /// All values, list after list.
    #[must_use]
    pub fn values(&self) -> &[T] {
        &self.values
    }

    /// How many lists there are.
    #[must_use]
    pub fn len(&self) -> u32 {
        u32::try_from(self.starts.len().saturating_sub(1)).unwrap_or(u32::MAX)
    }

    /// True without a list.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::Random;

    #[test]
    fn it_acts_like_a_list_of_lists() {
        let mut random = Random::new(2);
        for _ in 0..500 {
            let count = random.below(12);
            let pairs: Vec<(u32, u32)> = (0..random.below(60))
                .map(|value| (random.below(15), value))
                .collect();
            let grouped = Grouped::new(count, &pairs);
            assert_eq!(grouped.len(), count);
            let runs: Vec<_> = pairs.chunks(7).collect();
            assert_eq!(Grouped::of_runs(count, &runs), grouped);
            for number in 0..16 {
                let own = pairs
                    .iter()
                    .filter(|pair| pair.0 == number && number < count);
                let slow: Vec<u32> = own.map(|pair| pair.1).collect();
                assert_eq!(grouped.of(number), slow);
            }
        }
    }
}
