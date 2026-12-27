//! The `MemberKind` type.

/// What a member of a type is. Methods are functions and no members.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum MemberKind {
    /// A value that each instance has.
    Field,
    /// One of the forms of a choice.
    Variant,
}
