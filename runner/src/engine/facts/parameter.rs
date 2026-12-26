//! The `Parameter` type.

use super::{NameId, ParameterKind};

/// A parameter of a function. Its function is the one whose `parameters` hold its row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parameter {
    /// Its name, or `None` for a pattern.
    pub name: Option<NameId>,
    /// Its type as written, with single spaces.
    pub written: Option<NameId>,
    /// Its role.
    pub kind: ParameterKind,
}
