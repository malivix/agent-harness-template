//! `switch` and `select`.

use super::super::super::answer::Reason;
use super::super::super::facts::{Keyword, LiteralUse, Node, NodeKind, Operator, TokenKind};
use super::Go;

/// What the patterns of the arms are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Patterns {
    Values,
    Types,
    /// One send or receive for each arm of a `select`.
    Channels,
}

impl Go<'_> {
    pub(super) fn switch(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Switch)?;
        let is_select = self.reader.is_keyword(Keyword::Select);
        self.reader.step()?;
        self.is_type_switch = false;
        if !self.reader.is_operator(Operator::BraceOpen) {
            self.condition()?;
        }
        let patterns = match (is_select, std::mem::take(&mut self.is_type_switch)) {
            (true, _) => Patterns::Channels,
            (_, true) => Patterns::Types,
            _ => Patterns::Values,
        };
        if self.reader.is_operator(Operator::BraceOpen) {
            self.reader.enter()?;
            let arms = self.arms(patterns)?;
            self.set_count(node, arms);
            self.reader.leave();
        } else {
            self.missing();
        }
        self.reader.close(node);
        Ok(())
    }

    /// Reads all arms. The result is how many.
    fn arms(&mut self, patterns: Patterns) -> Result<u32, Reason> {
        let Some(end) = self.open_group()? else {
            return Ok(0);
        };
        let mut arms = 0;
        while self.reader.place() < end {
            let since = self.reader.place();
            if self.is_arm() {
                self.arm(patterns, end)?;
                arms += 1;
            } else if self.is_separator() {
                self.reader.step()?;
            } else {
                self.end_statement()?;
                self.reader.moved(since)?;
            }
        }
        self.close_group(end)?;
        Ok(arms)
    }

    /// True at `case` and `default`.
    pub(super) fn is_arm(&self) -> bool {
        self.reader.is_keyword(Keyword::Case) || self.reader.is_keyword(Keyword::Default)
    }

    fn arm(&mut self, patterns: Patterns, end: u32) -> Result<(), Reason> {
        let is_default = self.reader.is_keyword(Keyword::Default);
        let node = self.reader.open(if is_default {
            NodeKind::DefaultArm
        } else {
            NodeKind::Arm
        })?;
        self.reader.step()?;
        if !is_default {
            let condition = self.reader.open(NodeKind::Condition)?;
            let count = self.patterns(patterns)?;
            self.reader.close(condition);
            self.set_count(node, count);
        }
        if !self.reader.eat_operator(Operator::Colon)? {
            self.missing();
            self.end_statement()?;
        }
        let block = self.reader.open(NodeKind::Block)?;
        self.statements(end)?;
        self.reader.close(block);
        if self.has_fallthrough() {
            self.set_flags(node, Node::FALLS_THROUGH);
        }
        self.reader.close(node);
        Ok(())
    }

    fn patterns(&mut self, patterns: Patterns) -> Result<u32, Reason> {
        // A `{` in a pattern never opens a body.
        let is_header = std::mem::take(&mut self.is_header);
        let mut count = 0;
        loop {
            match patterns {
                Patterns::Channels => {
                    self.simple_statement(LiteralUse::Pattern)?;
                }
                Patterns::Types => self.any_type()?,
                Patterns::Values => {
                    self.expression(LiteralUse::Pattern)?;
                }
            }
            count += 1;
            if patterns == Patterns::Channels || !self.reader.eat_operator(Operator::Comma)? {
                break;
            }
        }
        self.is_header = is_header;
        Ok(count)
    }

    /// True when the statement that was read last is `fallthrough`. The end of its line follows it.
    fn has_fallthrough(&self) -> bool {
        let tokens = self.reader.tokens();
        let last = self.reader.last() as usize;
        let word = (TokenKind::Keyword, Keyword::Fallthrough.code());
        let is_word = |place: usize| {
            let kind = tokens.kind.get(place).copied();
            kind.zip(tokens.value.get(place).copied()) == Some(word)
        };
        is_word(last) || last.checked_sub(1).is_some_and(is_word)
    }
}
