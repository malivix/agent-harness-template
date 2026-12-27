//! The `NameUse` type.

use std::cmp::Ordering;

use super::{NameFlags, NameId, RowId};
use crate::engine::Limits;

/// A name that stands in a function, 8 bytes. Each pair of function and name occurs once.
///
/// They sort by function and then by name, with the top of the file after all functions.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NameUse {
    /// The row of the function above the flags.
    place: u32,
    name: NameId,
}

const FLAG_BITS: u32 = 3;
const FLAGS: u32 = (1 << FLAG_BITS) - 1;
/// The code at the top of a file.
const TOP: u32 = u32::MAX >> FLAG_BITS;

// Each function has a token of its own, so its row always fits below `TOP`.
const _: () = assert!(Limits::FILE_TOKENS < TOP as usize);

impl NameUse {
    /// `name` in this row of `FileRecord::functions`, or at the top of the file.
    #[must_use]
    pub fn new(function: Option<RowId>, name: NameId, flags: NameFlags) -> Self {
        let row = function.map_or(TOP, |function| function.row().min(TOP));
        Self {
            place: row << FLAG_BITS | (u32::from(flags.0) & FLAGS),
            name,
        }
    }

    /// The function, or `None` at the top of the file.
    #[must_use]
    pub fn function(self) -> Option<RowId> {
        let row = self.place >> FLAG_BITS;
        (row != TOP).then(|| RowId::new(row))
    }

    /// The name.
    #[must_use]
    pub fn name(self) -> NameId {
        self.name
    }

    /// How it is used.
    #[must_use]
    pub fn flags(self) -> NameFlags {
        NameFlags(u8::try_from(self.place & FLAGS).unwrap_or(0))
    }

    /// The use of `name` in `function`, from `FileRecord::name_uses`.
    #[must_use]
    pub fn find(uses: &[Self], function: Option<RowId>, name: NameId) -> Option<Self> {
        let wanted = Self::new(function, name, NameFlags::default()).pair();
        let found = uses.binary_search_by_key(&wanted, |own| own.pair()).ok()?;
        Some(uses[found])
    }

    fn pair(self) -> (u32, NameId) {
        (self.place >> FLAG_BITS, self.name)
    }
}

impl Ord for NameUse {
    fn cmp(&self, other: &Self) -> Ordering {
        // The flags come last, so that a search needs only the pair.
        let flags = self.place.cmp(&other.place);
        self.pair().cmp(&other.pair()).then(flags)
    }
}

impl PartialOrd for NameUse {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
