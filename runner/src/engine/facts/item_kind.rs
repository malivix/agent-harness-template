//! The `ItemKind` type.

/// What a declared name stands for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ItemKind {
    /// A function or a method.
    Function,
    /// A type of any form: struct, enum, class, interface, trait, alias.
    Type,
    /// A value that never changes.
    Constant,
    /// A value that can change.
    Variable,
    /// A module inside a file.
    Module,
}
