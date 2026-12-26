//! Sets of operators, as one bit for each code, so that a look is one shift.

use super::super::super::facts::Operator;

/// Between two operands. `and`, `or`, `in`, `not in` and `is` are keywords.
pub(super) const BINARY: u128 = COMPARING
    | set(&[
        Operator::Plus,
        Operator::Minus,
        Operator::Star,
        Operator::Slash,
        Operator::Percent,
        Operator::At,
        Operator::BitAnd,
        Operator::BitOr,
        Operator::Caret,
        Operator::Power,
        Operator::FloorDivide,
        Operator::ShiftLeft,
        Operator::ShiftRight,
    ]);

/// Those that compare.
pub(super) const COMPARING: u128 = set(&[
    Operator::Same,
    Operator::Different,
    Operator::Less,
    Operator::Greater,
    Operator::LessOrEqual,
    Operator::GreaterOrEqual,
]);

/// Those that write what they read.
pub(super) const UPDATING: u128 = set(&[
    Operator::PlusEqual,
    Operator::MinusEqual,
    Operator::StarEqual,
    Operator::SlashEqual,
    Operator::PercentEqual,
    Operator::AtEqual,
    Operator::BitAndEqual,
    Operator::BitOrEqual,
    Operator::CaretEqual,
    Operator::PowerEqual,
    Operator::FloorDivideEqual,
    Operator::ShiftLeftEqual,
    Operator::ShiftRightEqual,
]);

/// An expression can begin with these.
pub(super) const STARTING: u128 = OPENING
    | set(&[
        Operator::BraceOpen,
        Operator::Plus,
        Operator::Minus,
        Operator::Star,
        Operator::Tilde,
        Operator::Ellipsis,
    ]);

/// The brackets of a call, an element and a list of targets.
pub(super) const OPENING: u128 = set(&[Operator::ParenOpen, Operator::BracketOpen]);

/// What goes on after an operand: `.`, `(` and `[`.
pub(super) const GOING_ON: u128 = OPENING | set(&[Operator::Dot]);

/// True when the operator with this code is in `set`.
pub(super) fn has(set: u128, code: u32) -> bool {
    set.checked_shr(code).is_some_and(|rest| rest & 1 == 1)
}

const fn set(operators: &[Operator]) -> u128 {
    let mut bits = 0;
    let mut index = 0;
    while index < operators.len() {
        bits |= 1 << operators[index].code();
        index += 1;
    }
    bits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_holds_its_operators_and_no_others() {
        let found: Vec<Operator> = Operator::ALL
            .iter()
            .copied()
            .filter(|operator| has(GOING_ON, operator.code()))
            .collect();
        let wanted = [Operator::ParenOpen, Operator::BracketOpen, Operator::Dot];
        assert_eq!(found, wanted);
        assert!(!has(u128::MAX, 128));
    }
}
