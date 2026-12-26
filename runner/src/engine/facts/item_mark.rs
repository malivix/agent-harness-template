//! The `ItemMark` type.

use super::{ItemKind, TokenSpan, Visibility};

/// A declared name, as the tree reader saw it. Which names are items is said at
/// [`Item`](super::Item). The items around an item come before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemMark {
    /// The token of its name.
    pub name: u32,
    /// What it is.
    pub kind: ItemKind,
    /// Who can use it.
    pub visibility: Visibility,
    /// The part that a user relies on: names, parameters and types without a body.
    pub signature: TokenSpan,
    /// The whole item.
    pub span: TokenSpan,
    /// Its name holds only inside of the function or the object literal around it.
    pub is_local: bool,
    /// The item around it, in `Tree::items`.
    pub owner: Option<u32>,
}
