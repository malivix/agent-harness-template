//! The `LiteralUse` type.

/// What a literal is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum LiteralUse {
    /// It is compared with something.
    Compared,
    /// It is an argument.
    Passed,
    /// It is a part of a value, such as a field or an item of a list.
    Built,
    /// It is a key or an index.
    Key,
    /// It is the expected value of an assertion.
    Expected,
    /// It is a pattern of an arm.
    Pattern,
    /// Anything else.
    Other,
}
