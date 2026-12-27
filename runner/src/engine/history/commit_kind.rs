//! The `CommitKind` type.

/// What a commit does, as its title and its parents say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CommitKind {
    /// It has more than one parent.
    Merge,
    /// It takes back another one.
    Revert,
    /// Its title says that it corrects a fault.
    Fix,
    /// Anything else.
    Other,
}
