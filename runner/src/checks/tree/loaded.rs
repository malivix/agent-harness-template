//! The `Tree` type of the `tree` module, in its own file (CODE-13).

use super::{Issue, SourceFile};

/// Every file reachable from the targets of one member, and what could not be followed.
#[derive(Debug, Default)]
pub struct Tree {
    /// The files, sorted by path.
    pub files: Vec<SourceFile>,
    /// The parts that cannot be read, in the order found.
    pub issues: Vec<Issue>,
}
