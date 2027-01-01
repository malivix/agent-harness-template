//! A mixed-radix index for the distinct tuples of one subset of options.
use super::domain::Space;
use crate::engine::{BitSet, Work, answer::Reason};

#[derive(Default)]
pub(super) struct Count {
    pub covered: u64,
    pub total: u64,
    pub first: Option<String>,
}
impl Count {
    fn add(&mut self, other: &Self) {
        self.covered += other.covered;
        self.total += other.total;
        if self.first.is_none() {
            self.first.clone_from(&other.first);
        }
    }
    pub(super) fn below(&self, other: &Self) -> bool {
        u128::from(self.covered) * u128::from(other.total)
            < u128::from(other.covered) * u128::from(self.total)
    }
}
struct Projection<'a> {
    space: &'a Space<'a>,
    columns: &'a [usize],
    width: u32,
}
impl<'a> Projection<'a> {
    fn new(space: &'a Space<'a>, columns: &'a [usize], work: &Work) -> Result<Self, Reason> {
        let mut width = 1u32;
        for &i in columns {
            let size = u32::try_from(space.axes[i].1.len()).map_err(|_size| Reason::TooLarge)?;
            width = width.checked_mul(size).ok_or(Reason::TooLarge)?;
        }
        work.draw(u64::from(width) + 1)?;
        Ok(Self {
            space,
            columns,
            width,
        })
    }
    fn index(&self, assignment: &[usize]) -> Result<u32, Reason> {
        let mut index = 0usize;
        for &i in self.columns {
            index = index * self.space.axes[i].1.len() + assignment[i];
        }
        u32::try_from(index).map_err(|_size| Reason::TooLarge)
    }
    fn describe(&self, number: u32) -> String {
        let mut rest = number as usize;
        let mut labels = Vec::new();
        for &i in self.columns.iter().rev() {
            let (name, values) = self.space.axes[i];
            labels.push(format!("{name}={}", values[rest % values.len()]));
            rest /= values.len();
        }
        labels.reverse();
        labels.join(", ")
    }
    // A partial tuple is legal only if at least one full configuration
    // containing it survives every exclusion, even on other columns.
    fn legal(&self, work: &Work) -> Result<BitSet, Reason> {
        let axes = &self.space.axes;
        let mut size = 1u64;
        for &(_, values) in axes {
            size = size
                .checked_mul(values.len() as u64)
                .ok_or(Reason::TooLarge)?;
        }
        work.draw(size.saturating_mul(1 + axes.len() as u64))?;
        let mut set = BitSet::with_room(self.width);
        let mut values = vec![0; axes.len()];
        for mut n in 0..size {
            for (slot, (_, domain)) in values.iter_mut().zip(axes) {
                *slot =
                    usize::try_from(n % domain.len() as u64).map_err(|_size| Reason::TooLarge)?;
                n /= domain.len() as u64;
            }
            if self.space.valid(&values, work)? {
                set.insert(self.index(&values)?);
            }
        }
        Ok(set)
    }
    fn measure(&self, work: &Work) -> Result<Count, Reason> {
        let legal = if self.space.excluded.is_empty() {
            None
        } else {
            Some(self.legal(work)?)
        };
        let total = legal.as_ref().map_or(u64::from(self.width), BitSet::len);
        if total == 0 {
            return Err(Reason::UnknownForm);
        }
        let mut seen = BitSet::with_room(self.width);
        work.draw(1 + self.space.tests.len() as u64 * self.columns.len() as u64)?;
        for test in &self.space.tests {
            seen.insert(self.index(test)?);
        }
        let first = (0..self.width)
            .find(|&n| !seen.contains(n) && legal.as_ref().is_none_or(|set| set.contains(n)));
        Ok(Count {
            covered: seen.len(),
            total,
            first: first.map(|i| self.describe(i)),
        })
    }
}
#[derive(Default)]
pub(super) struct Counts {
    pub all: Count,
    pub pairs: Count,
}

pub(super) fn count(
    space: &Space<'_>,
    strength: usize,
    changed: &[bool],
    work: &Work,
) -> Result<Counts, Reason> {
    let mut result = Counts::default();
    let mut visit = |columns: &[usize]| -> Result<(), Reason> {
        work.draw(1)?;
        let all = strength == columns.len();
        let pair = columns.len() == 2 && columns.iter().any(|&i| changed.get(i) == Some(&true));
        if all || pair {
            let coverage = Projection::new(space, columns, work)?.measure(work)?;
            if all {
                result.all.add(&coverage);
            }
            if pair {
                result.pairs.add(&coverage);
            }
        }
        Ok(())
    };
    let n = space.axes.len();
    for i in 0..n {
        visit(&[i])?;
        if strength < 2 && changed.is_empty() {
            continue;
        }
        for j in i + 1..n {
            visit(&[i, j])?;
            if strength == 3 {
                for k in j + 1..n {
                    visit(&[i, j, k])?;
                }
            }
        }
    }
    Ok(result)
}
