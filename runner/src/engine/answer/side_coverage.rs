//! The `SideCoverage` type.

use super::{Gap, LinkCount};
use crate::engine::BitSet;

/// What was to be read for a row on one side, and what was read.
///
/// The default is a side where nothing was expected and nothing is missing: a base without a file
/// of this language, for example. Everything is new against it. A side that could not be listed
/// has a gap, and a base that nobody looked for is [`BaseCoverage::Unknown`].
///
/// [`BaseCoverage::Unknown`]: super::BaseCoverage::Unknown
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SideCoverage {
    expected: BitSet,
    read: BitSet,
    gaps: Vec<Gap>,
    links: LinkCount,
    /// The row is about the run and expects no file.
    is_run: bool,
}

impl SideCoverage {
    /// The coverage of one side.
    ///
    /// `expected` and `read` hold the numbers of the `FileId`s in scope, or for a row of an
    /// adapter the positions of its items in the request. `gaps` names what is missing, and a
    /// fault of the file list itself. `links` counts only the links that can alter the answer of
    /// this row: an unresolved import matters for a cycle, a call to a package does not.
    #[must_use]
    pub fn new(expected: BitSet, read: BitSet, gaps: Vec<Gap>, links: LinkCount) -> Self {
        Self {
            expected,
            read,
            gaps,
            links,
            is_run: false,
        }
    }

    /// The coverage of a row about the run, its records or the change as a whole. No file is in
    /// scope, so only `gaps` can stand between the row and a clear answer.
    #[must_use]
    pub fn of_run(gaps: Vec<Gap>) -> Self {
        Self {
            gaps,
            is_run: true,
            ..Self::default()
        }
    }

    /// There is something to answer for: files, items or the run.
    pub(super) fn has_scope(&self) -> bool {
        self.is_run || !self.expected.is_empty()
    }

    /// Nothing was expected, and the list itself is complete.
    pub(super) fn is_empty(&self) -> bool {
        !self.has_scope() && self.gaps.is_empty()
    }

    /// Everything that was expected was read in full. True when nothing was expected and nothing
    /// is missing.
    pub(super) fn is_read(&self) -> bool {
        self.gaps.is_empty() && self.expected.is_subset(&self.read)
    }

    /// No link that matters is doubtful or missing.
    pub(super) fn is_linked(&self) -> bool {
        self.links.is_clear()
    }

    /// Everything was read, and every link is clear.
    pub(super) fn is_whole(&self) -> bool {
        self.is_read() && self.is_linked()
    }

    /// A link leads nowhere. No finding can be named for it.
    pub(super) fn has_missing_link(&self) -> bool {
        self.links.missing > 0
    }

    pub(super) fn gaps(&self) -> &[Gap] {
        &self.gaps
    }
}
