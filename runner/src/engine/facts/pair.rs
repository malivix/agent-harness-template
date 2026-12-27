//! The `Pair` type.

use super::RowRef;
use crate::engine::answer::PairKind;

/// A function of a merge base and the same function of the head, as rows of
/// `FileRecord::functions`. Only functions in changed files have a pair in the list; every other
/// one is the same row on both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pair {
    /// The function at the base. `None` when it is new.
    pub base: Option<RowRef>,
    /// The function now. `None` when it is gone.
    pub head: Option<RowRef>,
    /// How sure that is.
    pub kind: PairKind,
}
