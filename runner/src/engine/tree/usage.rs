//! What a literal between two operators is used for. The rule is the same in all languages.

use super::super::facts::LiteralUse;

/// What an operator does with the values beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// It compares them, such as `==`.
    Compares,
    /// It keeps them apart, such as `&&` and `=`: each side is a value of its own.
    Parts,
    /// It makes one value of both, such as `+`.
    Joins,
}

/// The use of a literal with these operators beside it. `alone` holds when there is none.
///
/// `a == 1 + b` compares the sum, and `a == 1 && b` the number.
pub(super) fn usage_between(
    before: Option<Side>,
    after: Option<Side>,
    alone: LiteralUse,
) -> LiteralUse {
    let sides = [before, after];
    if sides == [None, None] {
        alone
    } else if sides.contains(&Some(Side::Joins)) || !sides.contains(&Some(Side::Compares)) {
        LiteralUse::Other
    } else {
        LiteralUse::Compared
    }
}
