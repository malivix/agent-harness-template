//! Says which form an argument has.

use super::super::facts::{Keyword, Operator, TokenKind, TokenSpan, Tokens, ValueForm};
use super::super::names::TokenMarks;

/// The form of the value at `span`, and whether its text is worth keeping.
///
/// A number with a sign is a literal too. The time is linear in the tokens outside of brackets,
/// and each token is outside of the brackets of only one argument.
pub(super) fn value_form(
    tokens: &Tokens,
    marks: &TokenMarks,
    span: TokenSpan,
) -> (ValueForm, bool) {
    let reader = Look { tokens, span };
    if marks.is_closure(span.first, span.last) {
        return (ValueForm::Closure, false);
    }
    let form = reader.form();
    let has_value = !matches!(
        form,
        ValueForm::Call | ValueForm::Closure | ValueForm::Other
    );
    (form, has_value)
}

struct Look<'a> {
    tokens: &'a Tokens,
    span: TokenSpan,
}

impl Look<'_> {
    fn form(&self) -> ValueForm {
        let first = self.span.first;
        let is_one = first == self.span.last;
        let is_negative = self.operator(first) == Some(Operator::Minus)
            && first + 1 == self.span.last
            && self.kind(first + 1) == Some(TokenKind::Number);
        if is_negative || (is_one && self.is_literal(first)) {
            return ValueForm::Literal;
        }
        if is_one && self.is_flag(first) {
            return ValueForm::Flag;
        }
        if self.is_name(first) {
            return self.chain(first);
        }
        // `new A()` and `await f()`.
        let is_word = |word| self.keyword(first) == Some(word);
        if (is_word(Keyword::New) || is_word(Keyword::Await))
            && self.is_name(first + 1)
            && self.chain(first + 1) == ValueForm::Call
        {
            return ValueForm::Call;
        }
        ValueForm::Other
    }

    /// Names with dots, calls and indexes, up to the end of the span. The last part gives the form.
    fn chain(&self, first: u32) -> ValueForm {
        let mut form = ValueForm::Name;
        let mut is_plain = true;
        let mut at = first + 1;
        while at <= self.span.last {
            let operator = self.operator(at);
            let is_dot = matches!(
                operator,
                Some(Operator::Dot | Operator::OptionalDot | Operator::PathSeparator)
            );
            if is_dot && self.is_member(at + 1) {
                form = if is_plain {
                    ValueForm::Path
                } else {
                    ValueForm::Other
                };
                at += 2;
                continue;
            }
            is_plain = false;
            form = match operator {
                Some(Operator::ParenOpen) => ValueForm::Call,
                Some(Operator::BracketOpen) => ValueForm::Other,
                _ => return ValueForm::Other,
            };
            let Some(mate) = self.mate(at) else {
                return ValueForm::Other;
            };
            at = mate + 1;
        }
        form
    }

    fn mate(&self, token: u32) -> Option<u32> {
        let mate = *self.tokens.mate.get(token as usize)?;
        (mate > token && mate <= self.span.last).then_some(mate)
    }

    fn kind(&self, token: u32) -> Option<TokenKind> {
        self.tokens.kind.get(token as usize).copied()
    }

    fn value(&self, token: u32) -> Option<u32> {
        self.tokens.value.get(token as usize).copied()
    }

    fn operator(&self, token: u32) -> Option<Operator> {
        (self.kind(token)? == TokenKind::Operator)
            .then(|| self.value(token))?
            .and_then(Operator::from_code)
    }

    fn keyword(&self, token: u32) -> Option<Keyword> {
        (self.kind(token)? == TokenKind::Keyword)
            .then(|| self.value(token))?
            .and_then(Keyword::from_code)
    }

    fn is_literal(&self, token: u32) -> bool {
        matches!(self.kind(token), Some(TokenKind::Number | TokenKind::Text))
    }

    fn is_flag(&self, token: u32) -> bool {
        matches!(
            self.keyword(token),
            Some(Keyword::True | Keyword::False | Keyword::PyTrue | Keyword::PyFalse)
        )
    }

    fn is_name(&self, token: u32) -> bool {
        let is_word = matches!(
            self.keyword(token),
            Some(
                Keyword::SelfValue
                    | Keyword::SelfType
                    | Keyword::This
                    | Keyword::Super
                    | Keyword::Crate
            )
        );
        is_word || self.kind(token) == Some(TokenKind::Name)
    }

    /// `a.0` and `a.class` are members too.
    fn is_member(&self, token: u32) -> bool {
        matches!(
            self.kind(token),
            Some(TokenKind::Name | TokenKind::Number | TokenKind::Keyword)
        )
    }
}
