//! Numbers and texts, and what they are used for.

use super::super::super::answer::Reason;
use super::super::super::facts::{LiteralMark, LiteralUse, Operator, TokenKind};
use super::super::usage::{Side, usage_between};
use super::item::Context;
use super::{Script, operator_token};

/// Methods whose argument is the expected value: `expect(x).toBe(1)`.
const MATCHERS: [&[u8]; 9] = [
    b"toBe",
    b"toBeCloseTo",
    b"toContain",
    b"toEqual",
    b"toHaveLength",
    b"toMatch",
    b"toStrictEqual",
    b"toThrow",
    b"toThrowError",
];

/// Functions of `assert` whose second argument is the expected value.
const EQUALS: [&[u8]; 4] = [b"deepEqual", b"deepStrictEqual", b"equal", b"strictEqual"];

/// The place of the expected value among the arguments of a call. `first` is the first name of
/// its callee, when that has names only, and `name` is the last one.
pub(super) fn expected_argument(first: Option<&[u8]>, name: &[u8]) -> Option<u32> {
    if MATCHERS.contains(&name) {
        return Some(0);
    }
    (first == Some(b"assert") && EQUALS.contains(&name)).then_some(1)
}

impl Script<'_> {
    /// Writes the literal here and moves over it. `first` is where its operand began.
    pub(super) fn literal(&mut self, first: u32, context: Context) -> Result<(), Reason> {
        let usage = self.usage(first, context);
        self.mark_literal(usage);
        self.reader.step()
    }

    /// Writes the token here as a literal.
    pub(super) fn mark_literal(&mut self, usage: LiteralUse) {
        let (token, function) = (self.reader.place(), self.scope.function);
        self.reader.tree().literals.push(LiteralMark {
            token,
            function,
            usage,
        });
    }

    fn usage(&self, first: u32, context: Context) -> LiteralUse {
        let place = self.reader.place();
        let has_sign = place == first + 1 && {
            let sign = self.token(first);
            sign == operator_token(Operator::Minus) || sign == operator_token(Operator::Plus)
        };
        let before = if place == first || has_sign {
            first
                .checked_sub(1)
                .and_then(|before| side(self.token(before)))
        } else {
            // Another sign, such as `!`, makes another value of it.
            Some(Side::Joins)
        };
        let after = self.reader.ahead(1);
        let is_whole = matches!(after.0, TokenKind::End | TokenKind::TemplateEnd)
            || [
                Operator::Comma,
                Operator::Semicolon,
                Operator::ParenClose,
                Operator::BracketClose,
                Operator::BraceClose,
                Operator::Colon,
            ]
            .iter()
            .any(|&end| after == operator_token(end));
        let after = (!is_whole).then(|| side(after).unwrap_or(Side::Joins));
        usage_between(before, after, context.usage)
    }

    /// Kind and value of any token.
    pub(super) fn token(&self, token: u32) -> (TokenKind, u32) {
        let tokens = self.reader.tokens();
        match (
            tokens.kind.get(token as usize),
            tokens.value.get(token as usize),
        ) {
            (Some(&kind), Some(&value)) => (kind, value),
            _ => (TokenKind::End, 0),
        }
    }
}

/// What a token does as an operator between two values. `None` when it is none.
fn side((kind, value): (TokenKind, u32)) -> Option<Side> {
    if kind != TokenKind::Operator {
        return None;
    }
    let operator = Operator::from_code(value)?;
    if matches!(
        operator,
        Operator::Same
            | Operator::Different
            | Operator::SameStrict
            | Operator::DifferentStrict
            | Operator::Less
            | Operator::Greater
            | Operator::LessOrEqual
            | Operator::GreaterOrEqual
    ) {
        return Some(Side::Compares);
    }
    if matches!(operator, Operator::And | Operator::Or | Operator::Coalesce) {
        return Some(Side::Parts);
    }
    matches!(
        operator,
        Operator::Plus
            | Operator::Minus
            | Operator::Star
            | Operator::Slash
            | Operator::Percent
            | Operator::Power
            | Operator::BitAnd
            | Operator::BitOr
            | Operator::Caret
            | Operator::ShiftLeft
            | Operator::ShiftRight
            | Operator::ShiftRightZero
    )
    .then_some(Side::Joins)
}
