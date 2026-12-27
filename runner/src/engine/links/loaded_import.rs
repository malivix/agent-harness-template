//! The `LoadedImport` type.

use super::super::facts::{FileId, NameId};

/// A module of the project that a call may load together with its own file. See
/// [`Load`](super::super::facts::Load).
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct LoadedImport {
    /// The file with the call.
    pub from: FileId,
    /// The line of the call.
    pub line: u32,
    /// The path. `None` when only the program knows it.
    pub path: Option<NameId>,
    /// The file that it leads to. `None` when nobody can say which one it is.
    pub to: Option<FileId>,
}
