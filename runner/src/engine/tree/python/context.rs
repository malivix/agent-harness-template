//! The `Context` type.

use super::super::super::facts::{ImportKind, LiteralUse};

/// What stands around the next token. It is copied when a function or a class starts and put back
/// at its end.
#[derive(Clone, Copy)]
pub(super) struct Context {
    /// What the scope is.
    pub(super) scope: Scope,
    /// The function around, in `Tree::functions`.
    pub(super) function: Option<u32>,
    /// The function or class around, in `Tree::items`.
    pub(super) owner: Option<u32>,
    /// The number of the name that holds the object in a method, such as `self`.
    pub(super) receiver: Option<u32>,
    /// The loops of the same function around.
    pub(super) loops: u8,
    /// All that stands around can be used from other files.
    pub(super) is_public: bool,
    /// When an import counts here.
    pub(super) imports: ImportKind,
    /// What a literal is used for here.
    pub(super) usage: LiteralUse,
}

/// The kind of a scope.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Scope {
    /// The top of the file.
    Module,
    /// The body of a class.
    Class,
    /// The body of a function.
    Function,
}

impl Default for Context {
    fn default() -> Self {
        Self {
            scope: Scope::Module,
            function: None,
            owner: None,
            receiver: None,
            loops: 0,
            is_public: true,
            imports: ImportKind::Normal,
            usage: LiteralUse::Other,
        }
    }
}

impl Context {
    /// The context in the body of a function that stands here. `own` is its row and `item` the
    /// row of its item.
    pub(super) fn in_function(self, own: u32, item: u32) -> Self {
        Self {
            scope: Scope::Function,
            function: Some(own),
            owner: Some(item),
            receiver: None,
            loops: 0,
            is_public: false,
            imports: if self.imports == ImportKind::TypeOnly {
                ImportKind::TypeOnly
            } else {
                ImportKind::Late
            },
            usage: LiteralUse::Other,
        }
    }
}
