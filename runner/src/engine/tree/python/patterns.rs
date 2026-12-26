//! The patterns of a `case`.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    Access, FieldMark, Keyword, LiteralUse, Operator, TokenKind, TokenSpan,
};
use super::target::Target;
use super::{Python, UNDERSCORE};

/// What the arm needs to know of its pattern.
#[derive(Clone, Copy)]
pub(super) struct Pattern {
    /// The parts between bars.
    pub(super) choices: u32,
    /// It takes every value.
    pub(super) takes_all: bool,
}

impl Python<'_> {
    /// One pattern, or several with commas between them, which take only a list.
    pub(super) fn patterns(&mut self) -> Result<Pattern, Reason> {
        let is_starred = self.eat(Operator::Star)?;
        let mut pattern = self.pattern()?;
        pattern.takes_all &= !is_starred;
        while self.eat(Operator::Comma)? {
            pattern = Pattern {
                choices: 1,
                takes_all: false,
            };
            if !self.is_at_pattern() {
                break;
            }
            self.eat(Operator::Star)?;
            self.pattern()?;
        }
        Ok(pattern)
    }

    fn is_at_pattern(&self) -> bool {
        !self.is(Operator::Colon)
            && !self.is(Operator::ParenClose)
            && !self.is(Operator::BracketClose)
            && !self.is_next(Operator::Equal)
            && !self.reader.is_keyword(Keyword::If)
    }

    /// `a | b as name`. It takes a level.
    fn pattern(&mut self) -> Result<Pattern, Reason> {
        self.reader.enter()?;
        let mut choices = 0;
        let mut takes_all;
        loop {
            takes_all = self.choice()?;
            choices += 1;
            if !self.eat(Operator::BitOr)? {
                break;
            }
        }
        if self.reader.eat_keyword(Keyword::As)? {
            self.caught_name()?;
        }
        self.reader.leave();
        Ok(Pattern { choices, takes_all })
    }

    fn caught_name(&mut self) -> Result<(), Reason> {
        if self.reader.kind() == TokenKind::Name {
            return self.write_name(Target::Bind);
        }
        self.unknown();
        Ok(())
    }

    /// One part between bars. True when it takes every value.
    fn choice(&mut self) -> Result<bool, Reason> {
        let kind = self.reader.kind();
        if kind == TokenKind::Name {
            return self.named_pattern();
        }
        if kind == TokenKind::Number || self.is(Operator::Minus) || self.is(Operator::Plus) {
            self.number_pattern()?;
        } else if kind == TokenKind::Operator {
            return self.group_pattern();
        } else if kind == TokenKind::Text {
            self.using(LiteralUse::Pattern, Self::texts)?;
        } else if matches!(
            self.reader.keyword(),
            Some(Keyword::PyNone | Keyword::PyTrue | Keyword::PyFalse)
        ) {
            self.reader.step()?;
        } else {
            self.unknown();
        }
        Ok(false)
    }

    /// `-1`, `2.5` or `1 + 2j`, and from Python 3.15 on `+1`.
    fn number_pattern(&mut self) -> Result<(), Reason> {
        loop {
            if !self.eat(Operator::Minus)? {
                self.eat(Operator::Plus)?;
            }
            if self.reader.kind() != TokenKind::Number {
                self.unknown();
                return Ok(());
            }
            self.using(LiteralUse::Pattern, Self::literal)?;
            if !self.eat(Operator::Plus)? && !self.is(Operator::Minus) {
                return Ok(());
            }
        }
    }

    /// `_`, `name`, `a.b` or `Class(...)`.
    fn named_pattern(&mut self) -> Result<bool, Reason> {
        let first = self.reader.place();
        if !self.is_next(Operator::Dot) && !self.is_next(Operator::ParenOpen) {
            if self.reader.ahead(0) == UNDERSCORE {
                self.reader.step()?;
            } else {
                self.write_name(Target::Bind)?;
            }
            return Ok(true);
        }
        self.reader.step()?;
        while self.eat(Operator::Dot)? {
            if self.reader.kind() != TokenKind::Name {
                self.unknown();
                return Ok(false);
            }
            let field = self.reader.place();
            let receiver = TokenSpan {
                first,
                last: field - 2,
            };
            let function = self.context.function;
            self.reader.tree().field_uses.push(FieldMark {
                function,
                receiver,
                field,
                access: Access::Read,
            });
            self.reader.step()?;
        }
        if self.is(Operator::ParenOpen) {
            self.group_pattern()?;
        }
        Ok(false)
    }

    /// Patterns in brackets: a part in round ones, a list, the fields of a class, or keys with
    /// their patterns. Only one in round brackets can take every value.
    fn group_pattern(&mut self) -> Result<bool, Reason> {
        let Some(end) = self.reader.mate() else {
            self.unknown();
            return Ok(false);
        };
        let is_round = self.is(Operator::ParenOpen);
        let is_brace = self.is(Operator::BraceOpen);
        self.reader.step()?;
        let mut takes_all = false;
        if is_brace {
            self.key_patterns(end)?;
        } else if self.reader.place() < end {
            if self.is_next(Operator::Equal) {
                self.field_patterns(end)?;
            } else {
                takes_all = self.patterns()?.takes_all && is_round;
                self.field_patterns(end)?;
            }
        }
        self.leave_group(end)?;
        Ok(takes_all)
    }

    /// `name=pattern` parts. They stand last in the brackets of a class.
    fn field_patterns(&mut self, end: u32) -> Result<(), Reason> {
        while self.reader.place() < end
            && self.reader.kind() == TokenKind::Name
            && self.is_next(Operator::Equal)
        {
            self.reader.step()?;
            self.reader.step()?;
            self.pattern()?;
            self.eat(Operator::Comma)?;
        }
        Ok(())
    }

    /// `key: pattern` parts and `**rest`.
    fn key_patterns(&mut self, end: u32) -> Result<(), Reason> {
        while self.reader.place() < end {
            if self.eat(Operator::Power)? {
                self.caught_name()?;
            } else {
                self.choice()?;
                if !self.eat(Operator::Colon)? {
                    self.unknown();
                    break;
                }
                self.pattern()?;
            }
            if !self.eat(Operator::Comma)? {
                break;
            }
        }
        Ok(())
    }
}
