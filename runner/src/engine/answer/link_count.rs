//! The `LinkCount` type.

/// How many links an answer rests on, by how sure they are.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct LinkCount {
    /// One target, and nothing hides it.
    pub certain: u64,
    /// Several targets, or a receiver of unknown type.
    pub doubtful: u64,
    /// Nothing fits.
    pub missing: u64,
}

impl LinkCount {
    /// No link is doubtful or missing.
    #[must_use]
    pub fn is_clear(self) -> bool {
        self.doubtful == 0 && self.missing == 0
    }

    /// No link at all.
    #[must_use]
    pub fn is_empty(self) -> bool {
        self.certain == 0 && self.is_clear()
    }
}
