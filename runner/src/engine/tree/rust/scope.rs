//! The `Scope` type.

use super::super::super::facts::{NodeIndex, Visibility};

/// Where the nodes of an expression would go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Around {
    /// Between items or statements. An expression there needs a statement of its own.
    #[default]
    Items,
    /// Between the name of a function and its body. An expression there goes into the body.
    Signature,
    /// A statement or a condition is open.
    Expression,
}

/// What stands around the place of the reader. A rule that changes it puts the old one back.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Scope {
    /// The function around, in `Tree::functions`.
    pub(super) function: Option<u32>,
    /// The item around, in `Tree::items`.
    pub(super) owner: Option<u32>,
    /// The loops of this function around.
    pub(super) loops: u8,
    /// This part is built only for tests.
    pub(super) is_test: bool,
    /// Names made here hold only in the block around.
    pub(super) is_local: bool,
    /// Inside a trait or `impl`, and what its functions get when they have no `pub`.
    pub(super) member_of: Option<Visibility>,
    /// The text of `#[path = "x.rs"]` before the item that is read.
    pub(super) file: Option<u32>,
    /// The end of the bracket of a macro whose items are read.
    pub(super) macro_end: Option<u32>,
    pub(super) around: Around,
    /// The body of the function, opened before its `{` by an expression in the signature.
    pub(super) early_block: Option<NodeIndex>,
}
