//! Branches, loops, and blocks with a word before them.

use super::super::super::facts::{Keyword, LiteralUse, Node, NodeKind, Operator, TokenKind};
use super::expressions::Mode;
use super::{Done, Reader, words};

impl Reader<'_> {
    /// True when an expression that ends with a block stands here: `if`, `match`, a loop or a
    /// block, with its label.
    pub(super) fn starts_block(&self) -> bool {
        match self.on.ahead(0) {
            (TokenKind::Lifetime, _) => self.operator_ahead(1) == Some(Operator::Colon),
            (TokenKind::Operator, code) => code == Operator::BraceOpen.code(),
            (TokenKind::Keyword, code) => match Keyword::from_code(code) {
                Some(Keyword::If | Keyword::Match | Keyword::Loop | Keyword::While) => true,
                Some(Keyword::For) => self.operator_ahead(1) != Some(Operator::Less),
                Some(Keyword::Unsafe | Keyword::Const) => {
                    self.operator_ahead(1) == Some(Operator::BraceOpen)
                }
                _ => false,
            },
            (TokenKind::Name, words::TRY) => self.operator_ahead(1) == Some(Operator::BraceOpen),
            _ => false,
        }
    }

    pub(super) fn block_like(&mut self) -> Done {
        let first = self.on.place();
        if self.on.kind() == TokenKind::Lifetime {
            self.on.step()?;
            self.on.step()?;
        }
        match self.on.keyword() {
            Some(Keyword::If) => self.branches(),
            Some(Keyword::Match) => self.matches(),
            Some(Keyword::Loop | Keyword::While | Keyword::For) => self.any_loop(first),
            Some(Keyword::Unsafe | Keyword::Const) => {
                self.on.step()?;
                self.block_from(first, 0, None)
            }
            _ => {
                if self.is_word(words::TRY) {
                    self.on.step()?;
                }
                self.needed_block(first)
            }
        }
    }

    fn needed_block(&mut self, first: u32) -> Done {
        if self.on.is_operator(Operator::BraceOpen) {
            return self.block_from(first, 0, None);
        }
        self.unexpected();
        Ok(())
    }

    /// An `if` with all its `else if`. The chain is a loop, because it can be long.
    fn branches(&mut self) -> Done {
        self.on.enter()?;
        let base = self.chained.len();
        loop {
            let node = self.on.open(NodeKind::If)?;
            if self.chained.len() > base {
                self.change(node, |node| node.flags = Node::CHAINED);
            }
            self.chained.push(node);
            self.on.step()?;
            self.condition(Mode::Header)?;
            let first = self.on.place();
            self.needed_block(first)?;
            if !self.on.eat_keyword(Keyword::Else)? {
                break;
            }
            if self.on.is_keyword(Keyword::If) {
                continue;
            }
            if self.on.is_operator(Operator::BraceOpen) {
                self.else_block()?;
            } else {
                self.unexpected();
            }
            break;
        }
        while self.chained.len() > base {
            if let Some(node) = self.chained.pop() {
                self.on.close(node);
            }
        }
        self.on.leave();
        Ok(())
    }

    fn matches(&mut self) -> Done {
        self.on.enter()?;
        let node = self.on.open(NodeKind::Switch)?;
        self.on.step()?;
        self.condition(Mode::Header)?;
        let mut count = 0_u16;
        if !self.on.is_operator(Operator::BraceOpen) {
            self.unexpected();
        } else if let Some(end) = self.open_group()? {
            while self.on.place() < end {
                self.attributes()?;
                if self.on.place() < end {
                    self.arm(end)?;
                    count = count.saturating_add(1);
                }
            }
            self.close_group(end)?;
        }
        self.change(node, |node| node.count = count);
        self.on.close(node);
        self.on.leave();
        Ok(())
    }

    /// `pattern if guard => value,`.
    fn arm(&mut self, end: u32) -> Done {
        let kind = if self.is_rest() {
            NodeKind::DefaultArm
        } else {
            NodeKind::Arm
        };
        let node = self.on.open(kind)?;
        let condition = self.on.open(NodeKind::Condition)?;
        let count = self.patterns()?;
        if self.on.eat_keyword(Keyword::If)? {
            self.value(Mode::Plain, LiteralUse::Other)?;
        }
        self.on.close(condition);
        self.change(node, |node| node.count = count);
        if self.expect(Operator::FatArrow)? {
            self.attributes()?;
            let is_whole = self.arm_value()?;
            if !is_whole || self.on.is_operator(Operator::Comma) {
                self.next_in_list(end)?;
            }
        } else {
            self.next_in_list(end)?;
        }
        self.on.close(node);
        Ok(())
    }

    /// The value of an arm, always in a block. True when it needs no comma.
    fn arm_value(&mut self) -> Done<bool> {
        let after = self.on.mate().map(|mate| mate + 1);
        let goes_on = after.is_some_and(|after| {
            self.token_is(after, Operator::Dot) || self.token_is(after, Operator::Question)
        });
        if self.on.is_operator(Operator::BraceOpen) && !goes_on {
            self.block(None)?;
            return Ok(true);
        }
        let block = self.on.open(NodeKind::Block)?;
        let is_whole = self.bare_statement()?;
        self.on.close(block);
        Ok(is_whole)
    }

    /// True at `_ =>`, also in `()`. With a guard the arm does not take all that is left.
    fn is_rest(&self) -> bool {
        let is_in_group = self.on.is_operator(Operator::ParenOpen);
        let offset = u32::from(is_in_group);
        let closes = !is_in_group || self.operator_ahead(2) == Some(Operator::ParenClose);
        self.on.ahead(offset) == (TokenKind::Name, words::UNDERSCORE)
            && closes
            && self.operator_ahead(1 + 2 * offset) == Some(Operator::FatArrow)
    }

    /// `loop`, `while` or `for`. Its first token is the label, when it has one.
    fn any_loop(&mut self, first: u32) -> Done {
        self.on.enter()?;
        let node = self.open_at(NodeKind::Loop, first)?;
        let loops = self.scope.loops;
        if self.on.eat_keyword(Keyword::Loop)? {
            self.change(node, |node| node.flags = Node::ENDLESS);
            self.scope.loops = loops.saturating_add(1);
        } else if self.on.eat_keyword(Keyword::For)? {
            let condition = self.on.open(NodeKind::Condition)?;
            self.sure(Self::patterns)?;
            if self.on.eat_keyword(Keyword::In)? {
                self.value(Mode::Header, LiteralUse::Other)?;
            } else {
                self.unexpected();
            }
            self.on.close(condition);
            self.scope.loops = loops.saturating_add(1);
        } else {
            self.on.step()?;
            // The test runs in each round.
            self.scope.loops = loops.saturating_add(1);
            self.condition(Mode::Header)?;
        }
        let body = self.on.place();
        self.needed_block(body)?;
        self.scope.loops = loops;
        self.on.close(node);
        self.on.leave();
        Ok(())
    }
}
