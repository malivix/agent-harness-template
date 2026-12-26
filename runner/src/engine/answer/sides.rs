//! The `Sides` type.

use std::cmp::Ordering;

use super::{BaseValue, Bound, Comparison, Direction, PairKind, Value};

/// A value at the head and at each merge base.
#[derive(Clone, Debug, PartialEq)]
pub struct Sides {
    /// The value now.
    pub head: Value,
    /// One entry for each best merge base, in the order of `Change::bases`. Empty when the row
    /// does not look at the base. An empty vector takes no memory of its own.
    pub bases: Vec<BaseValue>,
}

impl Sides {
    /// A value without a base.
    #[must_use]
    pub fn head(head: Value) -> Self {
        Self {
            head,
            bases: Vec::new(),
        }
    }

    /// Compares the head with every merge base. "Worse" must hold at each base and must follow
    /// from the bounds; "not worse" at one base is enough.
    #[must_use]
    pub fn compare(&self, bad: Direction) -> Comparison {
        let mut absent = 0;
        let mut worse = 0;
        for base in &self.bases {
            match base {
                BaseValue::Absent => absent += 1,
                BaseValue::Known { value, pair, .. } if *pair != PairKind::Guessed => {
                    match is_worse(self.head, *value, bad) {
                        Some(true) => worse += 1,
                        Some(false) => return Comparison::NotWorse,
                        None => {}
                    }
                }
                BaseValue::Known { .. } | BaseValue::Unknown(_) => {}
            }
        }
        if absent == self.bases.len() {
            Comparison::NoBase
        } else if absent + worse == self.bases.len() {
            Comparison::Worse
        } else {
            Comparison::NotComparable
        }
    }
}

/// Whether `head` is worse than `base`, or `None` when the bounds leave it open.
fn is_worse(head: Value, base: Value, bad: Direction) -> Option<bool> {
    let order = head.amount.compare(base.amount)?;
    // Turn "less is worse" into "more is worse": the order and the bounds change sides.
    let (order, head_low, head_high, base_low, base_high) = match bad {
        Direction::Above => (
            order,
            is_low(head.bound),
            is_high(head.bound),
            is_low(base.bound),
            is_high(base.bound),
        ),
        Direction::Below => (
            order.reverse(),
            is_high(head.bound),
            is_low(head.bound),
            is_high(base.bound),
            is_low(base.bound),
        ),
    };
    let is_more = order == Ordering::Greater;
    let is_proven = if is_more {
        head_low && base_high
    } else {
        head_high && base_low
    };
    is_proven.then_some(is_more)
}

/// The truth is not below the printed value.
fn is_low(bound: Bound) -> bool {
    matches!(bound, Bound::Exact | Bound::AtLeast)
}

/// The truth is not above the printed value.
fn is_high(bound: Bound) -> bool {
    matches!(bound, Bound::Exact | Bound::AtMost)
}

#[cfg(test)]
mod tests {
    use super::super::{Amount, Reason};
    use super::*;

    const BOUNDS: [Bound; 4] = [Bound::Exact, Bound::AtLeast, Bound::AtMost, Bound::Estimate];

    fn known(count: u64, bound: Bound) -> BaseValue {
        BaseValue::same(Value {
            amount: Amount::Count(count),
            bound,
        })
    }

    fn sides(head: u64, bases: Vec<BaseValue>) -> Sides {
        Sides {
            head: Value::count(head),
            bases,
        }
    }

    /// The numbers from 0 to 4 that a printed value can stand for.
    fn meanings(count: u64, bound: Bound) -> Vec<u64> {
        (0..5)
            .filter(|&truth| match bound {
                Bound::Exact => truth == count,
                Bound::AtLeast => truth >= count,
                Bound::AtMost => truth <= count,
                Bound::Estimate => true,
            })
            .collect()
    }

    /// Every pair of small values and bounds, against each truth that they allow.
    #[test]
    fn a_comparison_holds_for_every_truth_that_the_bounds_allow() {
        for bad in [Direction::Above, Direction::Below] {
            for case in 0..5 * 5 * 4 * 4 {
                let (head, base) = (case % 5, case / 5 % 5);
                let head_bound = BOUNDS[usize::try_from(case / 25 % 4).unwrap()];
                let base_bound = BOUNDS[usize::try_from(case / 100).unwrap()];
                let sides = Sides {
                    head: Value {
                        amount: Amount::Count(head),
                        bound: head_bound,
                    },
                    bases: vec![known(base, base_bound)],
                };
                let truths = meanings(head, head_bound).into_iter().flat_map(|now| {
                    let before = meanings(base, base_bound);
                    before.into_iter().map(move |before| (now, before))
                });
                let is_bad = |(now, before)| match bad {
                    Direction::Above => now > before,
                    Direction::Below => now < before,
                };
                match sides.compare(bad) {
                    Comparison::Worse => assert!({ truths }.all(is_bad)),
                    Comparison::NotWorse => assert!(!{ truths }.any(is_bad)),
                    Comparison::NoBase | Comparison::NotComparable => {}
                }
            }
        }
        let exact = sides(3, vec![known(2, Bound::Exact)]);
        assert_eq!(exact.compare(Direction::Above), Comparison::Worse);
        assert_eq!(exact.compare(Direction::Below), Comparison::NotWorse);
    }

    #[test]
    fn worse_means_worse_than_at_each_base() {
        let compare = |bases| sides(3, bases).compare(Direction::Above);
        let less = || known(2, Bound::Exact);
        let same = || known(3, Bound::Exact);
        assert_eq!(compare(vec![less(), less()]), Comparison::Worse);
        assert_eq!(compare(vec![less(), same()]), Comparison::NotWorse);
        assert_eq!(compare(vec![less(), BaseValue::Absent]), Comparison::Worse);
        assert_eq!(compare(vec![BaseValue::Absent]), Comparison::NoBase);
        assert_eq!(compare(Vec::new()), Comparison::NoBase);
        let unknown = || BaseValue::Unknown(Reason::TooLarge);
        assert_eq!(compare(vec![less(), unknown()]), Comparison::NotComparable);
        assert_eq!(compare(vec![same(), unknown()]), Comparison::NotWorse);
    }

    #[test]
    fn a_guessed_pair_is_never_worse() {
        let guessed = BaseValue::Known {
            value: Value::count(1),
            pair: PairKind::Guessed,
            path: None,
        };
        let found = sides(9, vec![guessed]).compare(Direction::Above);
        assert_eq!(found, Comparison::NotComparable);
    }
}
