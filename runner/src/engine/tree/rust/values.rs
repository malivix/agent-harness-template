//! Values without signs: literals, paths, groups, blocks, and what leaves a function or loop.

use super::super::super::facts::{Keyword, LiteralUse, Node, NodeKind, Operator, TokenKind};
use super::expressions::Mode;
use super::operand::{Form, Operand};
use super::{Done, Reader, words};

impl Reader<'_> {
    /// `return`, `break` or `continue`, with the value behind it.
    pub(super) fn leaving(&mut self, mode: Mode) -> Done {
        if self.on.is_keyword(Keyword::Return) {
            let node = self.on.open(NodeKind::Return)?;
            self.on.step()?;
            if self.starts_value(0, mode) {
                self.value(mode, LiteralUse::Other)?;
            }
            self.on.close(node);
            return Ok(());
        }
        let is_break = self.on.is_keyword(Keyword::Break);
        let kind = if is_break {
            NodeKind::Break
        } else {
            NodeKind::Continue
        };
        let node = self.on.leaf(kind)?;
        self.on.step()?;
        let has_label = self.on.kind() == TokenKind::Lifetime
            && self.operator_ahead(1) != Some(Operator::Colon);
        if has_label {
            self.change(node, |node| node.flags = Node::LABELED);
            self.on.step()?;
        }
        if is_break && self.starts_value(0, mode) {
            self.value(mode, LiteralUse::Other)?;
        }
        Ok(())
    }

    pub(super) fn primary(&mut self, mode: Mode, usage: LiteralUse) -> Done<Operand> {
        let first = self.on.place();
        let form = match self.on.ahead(0) {
            (TokenKind::Number | TokenKind::Text, _) => {
                self.literal(usage)?;
                Form::Literal(self.on.tree().literals.len() - 1)
            }
            (TokenKind::Name, _) if !self.starts_word_block(mode) => return self.chain(mode),
            (TokenKind::Operator, code) => match Operator::from_code(code) {
                Some(Operator::ParenOpen) => return self.group(usage),
                Some(Operator::BracketOpen) => self.array()?,
                Some(Operator::BraceOpen) => self.whole_block()?,
                Some(Operator::BitOr | Operator::Or) => {
                    self.closure(mode)?;
                    Form::Other
                }
                Some(Operator::PathSeparator | Operator::Less | Operator::ShiftLeft) => {
                    return self.chain(mode);
                }
                _ => Form::Absent,
            },
            (TokenKind::Keyword | TokenKind::Lifetime | TokenKind::Name, _) => {
                return self.keyword_value(mode);
            }
            _ => Form::Absent,
        };
        Ok(Operand::new(first, form))
    }

    fn whole_block(&mut self) -> Done<Form> {
        self.block_like()?;
        Ok(Form::Other)
    }

    /// `try {` or `gen {`. In a header the same text is a variable and a block.
    fn starts_word_block(&self, mode: Mode) -> bool {
        mode != Mode::Header
            && (self.is_word(words::TRY) || self.is_word(words::GEN))
            && (self.starts_block() || self.async_block_words().is_some())
    }

    fn keyword_value(&mut self, mode: Mode) -> Done<Operand> {
        let first = self.on.place();
        let mut form = Form::Other;
        if self.is_path_name() && self.on.kind() == TokenKind::Keyword {
            return self.chain(mode);
        }
        if self.on.is_keyword(Keyword::True) || self.on.is_keyword(Keyword::False) {
            self.on.step()?;
        } else if self.starts_block() {
            self.block_like()?;
        } else if let Some(words) = self.async_block_words() {
            for _ in 0..words {
                self.on.step()?;
            }
            self.block_from(first, 0, None)?;
        } else if self.starts_closure() {
            self.closure(mode)?;
        } else {
            form = Form::Absent;
        }
        Ok(Operand::new(first, form))
    }

    /// A path, with the macro or the `{ field: value }` behind it.
    fn chain(&mut self, mode: Mode) -> Done<Operand> {
        let first = self.on.place();
        let before = self.names.len();
        let (form, is_partial) = self.value_path()?;
        let form = if self.is_macro_here() {
            self.call_macro(before)?;
            if self.ends_with_brace() {
                Form::Block
            } else {
                Form::Other
            }
        } else if mode != Mode::Header && self.on.is_operator(Operator::BraceOpen) {
            self.struct_value()?;
            Form::Group
        } else {
            return Ok(Operand {
                is_partial,
                ..Operand::new(first, form)
            });
        };
        self.names.truncate(before);
        Ok(Operand::new(first, form))
    }

    /// `( ... )`: a value in brackets or a tuple. The names of a lone chain are handed out.
    fn group(&mut self, usage: LiteralUse) -> Done<Operand> {
        let first = self.on.place();
        let before = self.names.len();
        let mut whole = Operand::new(first, Form::Group);
        let Some(end) = self.open_group()? else {
            return Ok(whole);
        };
        if self.on.place() < end {
            let inner = self.expression(Mode::Plain, LiteralUse::Built)?;
            if self.on.place() == end {
                self.settle(inner, usage);
                whole.is_partial = inner.is_partial || inner.has_sign;
                if inner.has_sign {
                    self.names.truncate(before);
                }
            }
        }
        if self.on.place() < end {
            self.names.truncate(before);
            whole.is_partial = true;
            self.next_in_list(end)?;
            while self.on.place() < end {
                self.value(Mode::Plain, LiteralUse::Built)?;
                self.next_in_list(end)?;
            }
        }
        self.close_group(end)?;
        Ok(whole)
    }

    /// `[a, b]` or `[a; count]`.
    fn array(&mut self) -> Done<Form> {
        let Some(end) = self.open_group()? else {
            return Ok(Form::Other);
        };
        while self.on.place() < end {
            self.value(Mode::Plain, LiteralUse::Built)?;
            if self.on.eat_operator(Operator::Semicolon)? {
                self.value(Mode::Plain, LiteralUse::Other)?;
            }
            self.next_in_list(end)?;
        }
        self.close_group(end)?;
        Ok(Form::Group)
    }

    fn struct_value(&mut self) -> Done {
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.on.place() < end {
            self.attributes()?;
            if self.on.eat_operator(Operator::Range)? {
                if self.on.place() < end {
                    self.value(Mode::Plain, LiteralUse::Built)?;
                }
            } else if self.operator_ahead(1) == Some(Operator::Colon) {
                self.on.step()?;
                self.on.step()?;
                self.value(Mode::Plain, LiteralUse::Built)?;
            } else if self.on.kind() == TokenKind::Name {
                self.mark_field(self.on.place());
                self.on.step()?;
            }
            self.next_in_list(end)?;
        }
        self.close_group(end)
    }
}
