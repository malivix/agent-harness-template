//! The `Bound` type.

/// How a number or a list relates to the truth.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Bound {
    /// Neither more nor less.
    Exact,
    /// The truth is this or more.
    AtLeast,
    /// The truth is this or less.
    AtMost,
    /// Near the truth, on an unknown side of it.
    Estimate,
}

impl Bound {
    /// The bound of a sum after a part of its scope was left out.
    #[must_use]
    pub fn with_part_missing(self) -> Self {
        match self {
            Self::Exact | Self::AtLeast => Self::AtLeast,
            // An upper limit of a part says nothing about the whole.
            Self::AtMost | Self::Estimate => Self::Estimate,
        }
    }

    /// The bound that holds for both.
    #[must_use]
    pub fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::Exact, bound) | (bound, Self::Exact) => bound,
            (left, right) if left == right => left,
            _ => Self::Estimate,
        }
    }

    /// The words before a printed value. Empty for an exact one.
    #[must_use]
    pub fn words(self) -> &'static str {
        match self {
            Self::Exact => "",
            Self::AtLeast => "at least ",
            Self::AtMost => "at most ",
            Self::Estimate => "about ",
        }
    }
}
