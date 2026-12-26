//! The `ImportNameMark` type.

/// One name that an import brings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImportNameMark {
    /// The token of the name in the other file. A star is the token `*`.
    pub name: u32,
    /// The token of its name here, when it has another one.
    pub here: Option<u32>,
}
