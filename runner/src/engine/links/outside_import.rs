//! The `OutsideImport` type.

use super::super::facts::{FileId, NameId};

/// One import that leads to a package or to the standard library.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct OutsideImport {
    /// The file with the import.
    pub from: FileId,
    /// Its row in `FileRecord::imports`.
    pub import: u32,
    /// The path as written, which starts with the package.
    pub path: NameId,
}
