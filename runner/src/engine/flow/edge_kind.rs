//! The `EdgeKind` type.

/// When a way is taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum EdgeKind {
    /// Always.
    Next,
    /// The condition holds, or this arm fits.
    True,
    /// The condition does not hold, or no arm fits.
    False,
    /// Back to the head of a loop.
    Back,
    /// On an error: `?`, `throw`, or into a handler.
    Error,
}
