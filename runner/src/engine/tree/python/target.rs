//! The `Target` type.

/// How a target is written.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Target {
    /// By `=`. At the top of the file it makes an item, in a class a member.
    Set,
    /// By `for`, `with`, `as` or `:=`.
    Bind,
    /// By `+=` and its like.
    Update,
    /// By `del`. It leaves no node.
    Delete,
    /// By the `for` of a comprehension, whose names end with it.
    Inner,
}
