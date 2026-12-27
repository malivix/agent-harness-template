//! The `Comparison` type.

/// The value of the head beside the values at the merge bases.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Comparison {
    /// Worse than at each merge base.
    Worse,
    /// Not worse than at one merge base or more.
    NotWorse,
    /// The item is new at each merge base, so there is nothing to compare.
    NoBase,
    /// A bound on the wrong side, a guessed pair or an unknown base.
    NotComparable,
}
