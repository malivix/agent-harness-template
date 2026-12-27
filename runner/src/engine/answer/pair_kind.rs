//! The `PairKind` type.

/// How sure it is that an item of the head is an item of the base.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum PairKind {
    /// Same path, owner and name.
    Same,
    /// Another place, but the same body.
    Moved,
    /// By the rename that Git reports. No row says "worse" for such a pair.
    Guessed,
}
