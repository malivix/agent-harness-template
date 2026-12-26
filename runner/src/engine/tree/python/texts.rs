//! Numbers and texts, with the code in the holes of f-strings.

use super::super::super::answer::Reason;
use super::super::super::facts::{LiteralMark, LiteralUse, Operator, TokenKind};
use super::value::Value;
use super::{Python, row};

impl Python<'_> {
    /// A number, or texts that stand side by side and are one value.
    pub(super) fn texts(&mut self) -> Result<Value, Reason> {
        let literal = row(self.reader.tree().literals.len());
        if self.reader.kind() == TokenKind::Number {
            self.literal()?;
        } else {
            loop {
                let kind = self.reader.kind();
                if kind == TokenKind::Text {
                    self.literal()?;
                } else if kind != TokenKind::TemplateStart {
                    break;
                } else if self.reader.mate().is_some() {
                    self.template()?;
                } else {
                    self.unknown();
                    break;
                }
            }
        }
        Ok(Value {
            literal: Some(literal),
            ..Value::OTHER
        })
    }

    /// Writes the literal here and moves over its first token.
    pub(super) fn literal(&mut self) -> Result<(), Reason> {
        let mark = LiteralMark {
            token: self.reader.place(),
            function: self.context.function,
            usage: self.context.usage,
        };
        self.reader.tree().literals.push(mark);
        self.reader.step()
    }

    /// Sets the use of a literal that was read before its use was known.
    pub(super) fn set_usage(&mut self, value: Value, usage: LiteralUse) {
        if let Some(literal) = value.literal {
            let literals = &mut self.reader.tree().literals;
            if let Some(literal) = literals.get_mut(literal as usize) {
                literal.usage = usage;
            }
        }
    }

    /// `f"text {value!r:>{width}}"`.
    fn template(&mut self) -> Result<(), Reason> {
        let Some(end) = self.reader.mate() else {
            return Ok(());
        };
        self.literal()?;
        self.using(LiteralUse::Other, |own| own.pieces(end))?;
        self.leave_group(end)
    }

    /// Texts and holes up to `end`.
    fn pieces(&mut self, end: u32) -> Result<(), Reason> {
        while self.reader.place() < end {
            let mate = self.reader.mate();
            match (self.reader.kind(), mate) {
                (TokenKind::Text, _) => self.reader.step()?,
                (TokenKind::Operator, Some(mate)) if self.is(Operator::BraceOpen) => {
                    self.hole(mate)?;
                }
                _ => break,
            }
        }
        Ok(())
    }

    /// One hole. A format can hold holes again, so it takes a level.
    fn hole(&mut self, end: u32) -> Result<(), Reason> {
        self.reader.enter()?;
        self.reader.step()?;
        self.values()?;
        self.eat(Operator::Equal)?;
        if self.eat(Operator::Not)? && self.reader.kind() == TokenKind::Name {
            // `r`, `s` or `a`: how to turn the value into a text.
            self.reader.step()?;
        }
        if self.eat(Operator::Colon)? {
            self.pieces(end)?;
        }
        self.leave_group(end)?;
        self.reader.leave();
        Ok(())
    }
}
