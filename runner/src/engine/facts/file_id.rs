//! The `FileId` type.

/// A position in `SourceSet::files`.
///
/// One entry of that list is one version of one file: a changed file has an entry for the head
/// and one for each merge base where its bytes differ, and an unchanged file has one entry for
/// all sides. So a `FileId` names the same bytes in every [`Project`](crate::engine::Project) of
/// a run, and a [`RowRef`](super::RowRef) of the head never means a row of a base.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileId(pub u32);

impl FileId {
    /// The position as an index.
    #[must_use]
    pub fn index(self) -> usize {
        self.0 as usize
    }
}
