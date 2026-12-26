//! The `FoundCopies` type.

use super::super::answer::LineRange;
use super::CopyBlock;

/// What a search for the copies of one file gives.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FoundCopies {
    /// The blocks that also stand elsewhere, sorted.
    pub blocks: Vec<CopyBlock>,
    /// Lines whose text stands at too many places. It was compared with the nearest places only, so
    /// a copy of these lines can be missing, also one that is longer than a block here.
    pub doubtful: Vec<LineRange>,
}
