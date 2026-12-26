//! The `FieldMark` type.

use super::{Access, TokenSpan};

/// A use of a field, as the tree reader saw it. A method that is called is a call and no use of a
/// field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FieldMark {
    /// The function around it, in `Tree::functions`. `None` at the top of the file.
    pub function: Option<u32>,
    /// What stands before the dot, as written.
    pub receiver: TokenSpan,
    /// The token of the field.
    pub field: u32,
    /// Read or written.
    pub access: Access,
}
