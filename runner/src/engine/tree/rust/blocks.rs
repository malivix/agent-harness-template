//! Blocks and their statements.

use super::super::super::facts::{
    Keyword, LiteralUse, Node, NodeIndex, NodeKind, Operator, TokenKind,
};
use super::expressions::Mode;
use super::items::Stands;
use super::operand::{Form, Operand};
use super::scope::{Around, Scope};
use super::types::Bounds;
use super::{Done, Reader, words};

impl Reader<'_> {
    /// Reads `{ ... }` as a block. `early` is a block of this body that is open already.
    pub(super) fn block(&mut self, early: Option<NodeIndex>) -> Done {
        let first = self.on.place();
        self.block_from(first, 0, early)
    }

    /// The same for a block whose first token stands before its `{`, such as `unsafe`.
    pub(super) fn block_from(&mut self, first: u32, flags: u8, early: Option<NodeIndex>) -> Done {
        self.on.enter()?;
        let node = match early {
            Some(node) => node,
            None => self.on.open(NodeKind::Block)?,
        };
        self.change(node, |node| {
            node.token = first;
            node.flags = flags;
        });
        if let Some(end) = self.open_group()? {
            let before = self.scope;
            self.scope = Scope {
                is_local: true,
                member_of: None,
                around: Around::Items,
                ..before
            };
            while self.on.place() < end {
                let since = self.on.place();
                self.statement(end)?;
                self.on.moved(since)?;
            }
            self.scope = before;
            self.close_group(end)?;
        }
        self.on.close(node);
        self.on.leave();
        Ok(())
    }

    fn statement(&mut self, end: u32) -> Done {
        if self.can_start_item() && self.item(Stands::InCode)? || self.on.place() >= end {
            return Ok(());
        }
        if self.on.eat_operator(Operator::Semicolon)? {
            return Ok(());
        }
        let around = std::mem::replace(&mut self.scope.around, Around::Expression);
        let is_whole = if self.on.is_keyword(Keyword::Let) {
            self.let_statement()?;
            false
        } else {
            self.bare_statement()?
        };
        self.scope.around = around;
        if self.on.place() < end && !self.on.eat_operator(Operator::Semicolon)? && !is_whole {
            self.unread_statement(end)?;
        }
        Ok(())
    }

    /// Makes a gap of all up to the end of the statement.
    fn unread_statement(&mut self, end: u32) -> Done {
        let first = self.on.place();
        while self.on.place() < end && !self.on.is_operator(Operator::Semicolon) {
            self.on.skip_group()?;
        }
        self.gap_since(first);
        self.on.eat_operator(Operator::Semicolon)?;
        Ok(())
    }

    /// A quick look before the longer one of [`Reader::item`].
    fn can_start_item(&self) -> bool {
        match self.on.ahead(0) {
            (TokenKind::Name, word) => (words::UNION..=words::GEN).contains(&word),
            (TokenKind::Operator, code) => code == Operator::Hash.code(),
            (TokenKind::Keyword, _) => !matches!(
                self.on.keyword(),
                Some(Keyword::Let | Keyword::If | Keyword::Match | Keyword::Return | Keyword::For)
            ),
            _ => false,
        }
    }

    /// An expression as a statement or as the value of an arm. True when it needs no separator
    /// behind it, because it ends with a block.
    pub(super) fn bare_statement(&mut self) -> Done<bool> {
        let start = self.on.moment();
        let first = self.on.place();
        if self.is_leaving() {
            return self.leaving_statement();
        }
        if self.starts_block() {
            // The next token after a plain block is known at once. After an `if` it is not, so
            // a statement has to be put around it.
            let goes_on = self
                .on
                .mate()
                .is_some_and(|mate| self.is_method_at(mate + 1));
            let early = if goes_on {
                Some(self.on.open(NodeKind::Statement)?)
            } else {
                None
            };
            self.block_like()?;
            let statement = match early {
                Some(node) => node,
                None if self.is_method_at(self.on.place()) => {
                    self.on.wrap(start, NodeKind::Statement)?
                }
                None => return Ok(true),
            };
            let left = Operand::new(first, Form::Other);
            self.rest_of_expression(left, Mode::Plain)?;
            self.on.close(statement);
            return Ok(false);
        }
        let statement = self.on.open(NodeKind::Statement)?;
        let before = self.names.len();
        let value = self.expression(Mode::Statement, LiteralUse::Other)?;
        self.names.truncate(before);
        if value.form == Form::Absent {
            self.unexpected();
        }
        self.on.close(statement);
        Ok(value.form == Form::Block)
    }

    /// True when `.name` or `?` goes on with the value before `place`.
    fn is_method_at(&self, place: u32) -> bool {
        self.token_is(place, Operator::Dot) || self.token_is(place, Operator::Question)
    }

    fn is_leaving(&self) -> bool {
        matches!(
            self.on.keyword(),
            Some(Keyword::Return | Keyword::Break | Keyword::Continue)
        )
    }

    /// `return x`, `break` or `continue` that is a whole statement. A `break` with a value gets
    /// a statement around both.
    fn leaving_statement(&mut self) -> Done<bool> {
        let has_label = self.on.ahead(1).0 == TokenKind::Lifetime;
        let offset = 1 + u32::from(has_label);
        let has_value =
            self.on.is_keyword(Keyword::Break) && self.starts_value(offset, Mode::Plain);
        let statement = if has_value {
            Some(self.on.open(NodeKind::Statement)?)
        } else {
            None
        };
        self.leaving(Mode::Plain)?;
        if let Some(statement) = statement {
            self.on.close(statement);
        }
        Ok(false)
    }

    /// `let pattern: type = value else { ... };`, up to the `;`.
    fn let_statement(&mut self) -> Done {
        let statement = self.on.open(NodeKind::Statement)?;
        self.on.step()?;
        let has_else = self.has_else()?;
        if has_else {
            self.patterns()?;
        } else {
            self.sure(Self::patterns)?;
        }
        if self.on.eat_operator(Operator::Colon)? {
            self.needed_type(Bounds::Allowed)?;
        }
        if self.eat_equal()? {
            if has_else {
                let node = self.on.open(NodeKind::If)?;
                self.condition(Mode::Plain)?;
                if self.on.eat_keyword(Keyword::Else)? && self.on.is_operator(Operator::BraceOpen) {
                    self.block(None)?;
                } else {
                    self.unexpected();
                }
                self.on.close(node);
            } else {
                self.value(Mode::Plain, LiteralUse::Other)?;
            }
        }
        self.on.close(statement);
        Ok(())
    }

    /// True when the statement here is a `let ... else`. The language forbids a `}` before
    /// that `else`, and one always stands before the `else` of an `if`.
    fn has_else(&mut self) -> Done<bool> {
        let mut place = self.on.place();
        loop {
            self.on.fuel().draw(1)?;
            let is_else = self.token(place) == (TokenKind::Keyword, Keyword::Else.code());
            if is_else && !self.token_is(place - 1, Operator::BraceClose) {
                return Ok(true);
            }
            match self.next_beside(place) {
                Some(next) if !self.token_is(place, Operator::Semicolon) => place = next,
                _ => return Ok(false),
            }
        }
    }

    /// A value in a `Condition`.
    pub(super) fn condition(&mut self, mode: Mode) -> Done {
        let node = self.on.open(NodeKind::Condition)?;
        self.value(mode, LiteralUse::Other)?;
        self.on.close(node);
        Ok(())
    }

    /// The block of an `else`.
    pub(super) fn else_block(&mut self) -> Done {
        let first = self.on.place();
        self.block_from(first, Node::ELSE, None)
    }
}
