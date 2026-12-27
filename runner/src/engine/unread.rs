//! The `Unread` type.

use super::answer::Gap;
use super::facts::{FileId, SideSet, SourceSet};

/// What a run could not read. It keeps the version of each file, because a gap has only a path,
/// and an old version that is missing must not make the new one unknown.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Unread {
    /// Versions of files that were not read, or that changed meanwhile.
    pub files: Vec<(FileId, Gap)>,
    /// What belongs to no listed version, such as a file that appeared during the run. It counts
    /// for every side.
    pub list: Vec<Gap>,
}

impl Unread {
    /// The gaps of one side, for its `SideCoverage`. The faults of the list itself, in
    /// `SourceSet::gaps`, are among them: nobody knows on which side the missing file stands.
    #[must_use]
    pub fn of_side(&self, set: &SourceSet, side: SideSet) -> Vec<Gap> {
        // A number without a file is a fault of the caller. It counts for every side.
        let stands_there = |id| set.file(id).is_none_or(|file| file.side.has(side));
        let files = self.files.iter().filter(|(id, _)| stands_there(*id));
        let files = files.map(|(_, gap)| gap);
        let lists = set.gaps.iter().chain(&set.modules).chain(&self.list);
        lists.chain(files).cloned().collect()
    }

    /// Adds what another worker or the second look found.
    pub fn add(&mut self, other: Self) {
        self.files.extend(other.files);
        self.list.extend(other.list);
    }

    /// True when nothing is missing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty() && self.list.is_empty()
    }
}

#[cfg(test)]
mod tests;
