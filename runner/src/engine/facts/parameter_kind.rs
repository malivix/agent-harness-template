//! The `ParameterKind` type.

/// The role of a parameter.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum ParameterKind {
    /// The value on which a method is called: `self`, `this` or the receiver in Go.
    Receiver,
    /// A caller must give it.
    Needed,
    /// It has a default or can be left out.
    Optional,
    /// It takes all that is left.
    Rest,
}
