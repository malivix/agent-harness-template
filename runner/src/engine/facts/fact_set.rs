//! The `FactSet` type.

use super::FactGroup;

/// A set of fact groups, one bit for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct FactSet(u64);

impl FactSet {
    /// Every group. For tests of a join.
    pub const ALL: Self = Self(u64::MAX);

    /// These groups.
    #[must_use]
    pub const fn of(groups: &[FactGroup]) -> Self {
        let mut bits = 0;
        let mut index = 0;
        while index < groups.len() {
            bits |= 1 << groups[index] as u64;
            index += 1;
        }
        Self(bits)
    }

    /// The groups of both.
    #[must_use]
    pub const fn with(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    /// True when `group` is in the set.
    #[must_use]
    pub const fn has(self, group: FactGroup) -> bool {
        self.0 & (1 << group as u64) != 0
    }

    /// True when one of `groups` is in the set.
    #[must_use]
    pub const fn has_any(self, groups: &[FactGroup]) -> bool {
        self.meets(Self::of(groups))
    }

    /// True when both have a group in common.
    #[must_use]
    pub const fn meets(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}
