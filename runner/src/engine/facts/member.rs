//! The `Member` type.

use super::{MemberKind, NameId};

/// A field or a variant of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Member {
    /// Its name.
    pub name: NameId,
    /// Its type as written, or what a variant holds.
    pub written: Option<NameId>,
    /// What it is.
    pub kind: MemberKind,
    /// Its line.
    pub line: u32,
}
