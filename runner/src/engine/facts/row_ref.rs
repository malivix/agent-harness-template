//! The `RowRef` type.

use super::FileId;

/// A row of a list in the record of a file. Which list is said where it is used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct RowRef {
    /// The file.
    pub file: FileId,
    /// The position in the list.
    pub row: u32,
}

impl RowRef {
    /// The code at the top of a file, outside of every function, where a row of a function is
    /// expected.
    #[must_use]
    pub fn top(file: FileId) -> Self {
        Self {
            file,
            row: u32::MAX,
        }
    }

    /// True for [`RowRef::top`].
    #[must_use]
    pub fn is_top(self) -> bool {
        self.row == u32::MAX
    }
}
