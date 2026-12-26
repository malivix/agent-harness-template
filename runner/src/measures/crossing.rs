//! The `Crossing` type.

/// Whether a value is beyond the limit of its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Crossing {
    /// Yes.
    Beyond,
    /// No.
    Within,
    /// A bound on the wrong side, a guessed pair or an unknown base.
    NotComparable,
    /// Too few values for a percentile.
    TooFew,
    /// This kind of row shows its value and has no mark.
    NoMark,
    /// The limit is no single number. The unit reports only what is beyond it.
    ByUnit,
}
