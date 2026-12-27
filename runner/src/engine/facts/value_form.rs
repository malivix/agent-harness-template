//! The `ValueForm` type.

/// The form of an argument.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ValueForm {
    /// One number or text.
    Literal,
    /// `true` or `false`.
    Flag,
    /// One name.
    Name,
    /// Names with dots.
    Path,
    /// A call.
    Call,
    /// A function without a name.
    Closure,
    /// Anything else.
    Other,
}
