//! The formulas over the counts of one function.

use super::functions::Own;
use crate::engine::answer::{Amount, Bound, Value};
use crate::engine::facts::{Counts, FunctionFlags};

/// `v(G)` of `McCabe` without `&&` and `||`, and without the branches that only pass on an error.
pub(super) fn cyclomatic(own: &Own<'_>) -> Value {
    own.count(ways(own.counts(), own.passing))
}

/// The same number, for the sum over a type. `passing` branches only pass on an error.
pub(super) fn ways(counts: &Counts, passing: u64) -> u64 {
    let less = u64::from(counts.short_circuits).saturating_add(passing);
    strict_form(counts).saturating_sub(less).max(1)
}

/// The same with each `&&` and `||`, and with every branch.
pub(super) fn strict(own: &Own<'_>) -> Value {
    own.count(strict_form(own.counts()))
}

pub(super) fn depth(own: &Own<'_>) -> Value {
    own.count(u64::from(own.counts().depth))
}

pub(super) fn cognitive(own: &Own<'_>) -> Value {
    own.count(u64::from(own.counts().cognitive))
}

/// The paths as a power of two.
pub(super) fn paths(own: &Own<'_>) -> Value {
    own.number(as_number(own.counts().paths.max(1)).log2())
}

/// The length of the vector of assignments, branches (calls) and conditions of Fitzpatrick.
pub(super) fn abc(own: &Own<'_>) -> Value {
    let counts = own.counts();
    let conditions = [
        counts.decisions,
        counts.arms,
        counts.loops,
        counts.handlers,
        counts.short_circuits,
    ];
    let conditions: f64 = conditions.into_iter().map(f64::from).sum();
    let calls = f64::from(counts.assignments).hypot(f64::from(counts.calls));
    own.number(calls.hypot(conditions))
}

/// Halstead's volume: the tokens times the bits that name one of the different ones.
pub(in crate::measures) fn volume(own: &Own<'_>) -> Value {
    own.number(volume_of(own.counts()))
}

/// The form of Visual Studio, from 0 to 100.
pub(super) fn maintainability(own: &Own<'_>) -> Value {
    let counts = own.counts();
    let branches = strict_form(counts).saturating_sub(u64::from(counts.short_circuits));
    let sum = 171.0
        - 5.2 * volume_of(counts).max(1.0).ln()
        - 0.23 * as_number(branches)
        - 16.2 * f64::from(counts.code_lines.max(1)).ln();
    own.number((sum * 100.0 / 171.0).max(0.0))
}

fn strict_form(counts: &Counts) -> u64 {
    u64::from(counts.cyclomatic())
}

fn volume_of(counts: &Counts) -> f64 {
    let sum = |one: u32, other: u32| f64::from(one) + f64::from(other);
    let different = sum(counts.distinct_operators, counts.distinct_operands);
    sum(counts.operators, counts.operands) * different.max(1.0).log2()
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a logarithm of 15 digits is more than the row shows"
)]
fn as_number(count: u64) -> f64 {
    count as f64
}

impl Own<'_> {
    pub(in crate::measures) fn counts(&self) -> &Counts {
        &self.function.counts
    }

    /// A count of this function.
    pub(in crate::measures) fn count(&self, count: u64) -> Value {
        let bound = if self.is_whole() {
            Bound::Exact
        } else {
            Bound::AtLeast
        };
        Value {
            amount: Amount::Count(count),
            bound,
        }
    }

    fn number(&self, number: f64) -> Value {
        let bound = if self.is_whole() {
            Bound::Exact
        } else {
            Bound::Estimate
        };
        Value {
            amount: Amount::Number(number),
            bound,
        }
    }

    /// Every part was read and no count has stopped at the end of its type.
    pub(super) fn is_whole(&self) -> bool {
        let counts = self.counts();
        let small = [
            counts.decisions,
            counts.arms,
            counts.short_circuits,
            counts.loops,
            counts.handlers,
            counts.calls,
            counts.assignments,
            counts.depth,
        ];
        !self.function.flags.has(FunctionFlags::UNREAD_PART)
            && !small.contains(&u16::MAX)
            && counts.paths < 1 << 63
    }
}
