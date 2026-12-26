//! The tree reader for Python.

use super::super::answer::Reason;
use super::TreeReader;

/// See [`tree`](super::tree). The reader stands at the first token.
pub(super) fn tree(_reader: TreeReader<'_>) -> Result<(), Reason> {
    Err(Reason::NotBuilt)
}
