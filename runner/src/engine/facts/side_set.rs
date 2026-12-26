//! The `SideSet` type.

/// The sides on which a version of a file stands: the head, some of the merge bases, or both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct SideSet(u8);

impl SideSet {
    /// Only the head.
    pub const HEAD: Self = Self(1);

    /// The merge base at this position of `Change::bases`. At most four are read, and a higher
    /// position gives the empty set.
    #[must_use]
    pub fn base(position: usize) -> Self {
        if position < 4 {
            Self(2 << position)
        } else {
            Self::default()
        }
    }

    /// The sides of both.
    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// True when this set has a side of `other`.
    #[must_use]
    pub fn has(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}
