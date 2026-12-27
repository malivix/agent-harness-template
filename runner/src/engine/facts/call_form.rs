//! The `CallForm` type.

/// What the names of a call say.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum CallForm {
    /// They are all that is called.
    Whole,
    /// A part of the callee is no name.
    Partial,
    /// `name!()` of Rust. Macros have names of their own, and no list has them.
    Macro,
}
