//! The `TypeForm` type.

/// The form of a type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TypeForm {
    /// Values side by side: struct, class, record.
    Record,
    /// One of several: enum, or a union of literals.
    Choice,
    /// Only what others must have: trait, interface, protocol.
    Interface,
    /// Another name for a type.
    Alias,
    /// More methods for a type: `impl`.
    Extension,
}
