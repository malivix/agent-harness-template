//! The `Argument` type.

use super::{NameId, ValueForm};

/// An argument of a call. Its call is the one whose `arguments` hold its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Argument {
    /// The name that the caller writes, as in `f(size=1)`.
    pub name: Option<NameId>,
    /// The form of the value.
    pub form: ValueForm,
    /// The value as written, for a literal, a flag, a name or a path.
    pub value: Option<NameId>,
}
