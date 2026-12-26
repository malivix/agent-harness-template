//! The `Value` type.

use std::fmt;

use super::{Amount, Bound};

/// An amount and how it relates to the truth.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Value {
    /// The amount.
    pub amount: Amount,
    /// The bound that the unit knows. `judge` weakens it when a part was not read.
    pub bound: Bound,
}

impl Value {
    /// An exact amount.
    #[must_use]
    pub fn exact(amount: Amount) -> Self {
        Self {
            amount,
            bound: Bound::Exact,
        }
    }

    /// An exact count.
    #[must_use]
    pub fn count(count: u64) -> Self {
        Self::exact(Amount::Count(count))
    }

    /// What is left of the value after a part of its scope was not read. Only a count keeps a
    /// meaning: it is a lower bound then.
    #[must_use]
    pub fn with_part_missing(self) -> Option<Self> {
        match self.amount {
            Amount::Count(_) => Some(Self {
                amount: self.amount,
                bound: self.bound.with_part_missing(),
            }),
            Amount::Share { .. } | Amount::Number(_) | Amount::Yes(_) => None,
        }
    }
}

impl fmt::Display for Value {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.bound.words(), self.amount)
    }
}
