//! The `LineRange` type.

/// Lines of a file, both ends included, counted from 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LineRange {
    /// The first line.
    pub first: u32,
    /// The last line. Not before `first`.
    pub last: u32,
}

impl LineRange {
    /// One line.
    #[must_use]
    pub fn one(line: u32) -> Self {
        Self {
            first: line,
            last: line,
        }
    }

    /// True when both share a line.
    #[must_use]
    pub fn touches(self, other: Self) -> bool {
        self.first <= other.last && other.first <= self.last
    }
}
