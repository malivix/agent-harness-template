//! A planted fault for `rest_pat_in_fully_bound_structs`.

/// A pair of numbers.
#[derive(Clone, Copy, Debug)]
pub struct Pair {
    /// The first number.
    pub first: u8,
    /// The second number.
    pub second: u8,
}

/// Sums a pair with a needless rest pattern.
#[must_use]
pub fn sum(pair: Pair) -> u8 {
    let Pair { first, second, .. } = pair;
    first.saturating_add(second)
}
