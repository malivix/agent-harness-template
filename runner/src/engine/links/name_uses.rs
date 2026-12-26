//! The `NameUses` type.

use super::super::answer::LinkCount;
use super::super::facts::{NameId, RowRef};
use super::super::{Grouped, RowIndex};

/// Who declares a name and who uses an item.
#[derive(Clone, Debug)]
pub struct NameUses {
    declarations: Grouped<RowRef>,
    items: RowIndex,
    users: Grouped<RowRef>,
    counts: Vec<LinkCount>,
}

impl NameUses {
    /// The join from its parts. `declarations` has a list for each `NameId`. `users` and `counts`
    /// have an entry for each number of `items`.
    #[must_use]
    pub fn new(
        declarations: Grouped<RowRef>,
        items: RowIndex,
        users: Grouped<RowRef>,
        counts: Vec<LinkCount>,
    ) -> Self {
        Self {
            declarations,
            items,
            users,
            counts,
        }
    }

    /// The rows of `FileRecord::items` that declare `name`.
    #[must_use]
    pub fn declarations(&self, name: NameId) -> &[RowRef] {
        self.declarations.of(name.number())
    }

    /// The functions that use an item, certain and doubtful ones, and how sure that is. A use at
    /// the top of a file is [`RowRef::top`]. `None` when there is no such item.
    #[must_use]
    pub fn users(&self, item: RowRef) -> Option<(&[RowRef], LinkCount)> {
        let number = self.items.number(item)?;
        let count = self.counts.get(number as usize)?;
        Some((self.users.of(number), *count))
    }
}
