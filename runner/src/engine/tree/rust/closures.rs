//! Closures, and the words that they share with `async` blocks.

use super::super::super::facts::{
    ClosureMark, Keyword, LiteralUse, NodeIndex, NodeKind, Operator, TokenKind, TokenSpan,
};
use super::expressions::Mode;
use super::types::Bounds;
use super::{Done, Reader, words};

impl Reader<'_> {
    /// `async {`, `async move {` or `gen {`: how many words stand before the `{`.
    pub(super) fn async_block_words(&self) -> Option<u32> {
        let mut offset = 0;
        while offset < 3 {
            let is_word = matches!(
                self.keyword_ahead(offset),
                Some(Keyword::Async | Keyword::Move)
            ) || self.on.ahead(offset) == (TokenKind::Name, words::GEN);
            if !is_word {
                break;
            }
            offset += 1;
        }
        let is_block = offset > 0 && self.operator_ahead(offset) == Some(Operator::BraceOpen);
        is_block.then_some(offset)
    }

    /// True at a closure: its bars, or the words before them.
    pub(super) fn starts_closure(&self) -> bool {
        let mut offset = 0;
        while offset < 4 {
            match self.on.ahead(offset) {
                (TokenKind::Operator, code) => {
                    return code == Operator::BitOr.code() || code == Operator::Or.code();
                }
                (TokenKind::Keyword, code) => match Keyword::from_code(code) {
                    Some(Keyword::Move | Keyword::Async | Keyword::Static | Keyword::Const) => {}
                    Some(Keyword::For) => {
                        return self.operator_ahead(offset + 1) == Some(Operator::Less);
                    }
                    _ => return false,
                },
                _ => return false,
            }
            offset += 1;
        }
        false
    }

    pub(super) fn closure(&mut self, mode: Mode) -> Done {
        self.on.enter()?;
        let first = self.on.place();
        let node = self.on.open(NodeKind::Closure)?;
        let function = self.scope.function;
        let closures = &mut self.on.tree().closures;
        let span = TokenSpan { first, last: first };
        closures.push(ClosureMark {
            node,
            span,
            function,
        });
        let own = closures.len() - 1;
        if self.on.eat_keyword(Keyword::For)? {
            self.generics()?;
        }
        while matches!(
            self.on.keyword(),
            Some(Keyword::Move | Keyword::Async | Keyword::Static | Keyword::Const)
        ) {
            self.on.step()?;
        }
        let (count, body) = self.closure_head(mode)?;
        self.closure_body(mode, body)?;
        self.on.close(node);
        self.change(node, |node| node.count = count);
        let last = self.on.last().max(first);
        if let Some(mark) = self.on.tree().closures.get_mut(own) {
            mark.span.last = last;
        }
        self.on.leave();
        Ok(())
    }

    /// Reads the parameters and opens the body, which gets the names that they make: the marks
    /// of a closure have no place for them.
    fn closure_head(&mut self, mode: Mode) -> Done<(u16, NodeIndex)> {
        if self.on.eat_operator(Operator::Or)? {
            let kind = self.body_kind(self.on.place(), mode);
            return Ok((0, self.on.open(kind)?));
        }
        let (end, makes_names) = self.closing_bar()?;
        let kind = self.body_kind(end + 1, mode);
        let body = self.on.open(kind)?;
        if !self.expect(Operator::BitOr)? {
            return Ok((0, body));
        }
        let names = if kind == NodeKind::Block && makes_names {
            Some(self.on.open(NodeKind::Statement)?)
        } else {
            None
        };
        let mut count = 0_u16;
        while self.on.place() < end {
            self.attributes()?;
            self.pattern()?;
            if self.on.eat_operator(Operator::Colon)? {
                self.needed_type(Bounds::Allowed)?;
            }
            count = count.saturating_add(1);
            self.next_in_list(end)?;
        }
        if let Some(names) = names {
            self.on.close(names);
        }
        self.expect(Operator::BitOr)?;
        Ok((count, body))
    }

    /// Finds the second bar from the first one, and whether a name stands between them.
    fn closing_bar(&mut self) -> Done<(u32, bool)> {
        let mut makes_names = false;
        let mut place = self.on.place() + 1;
        while !self.token_is(place, Operator::BitOr) {
            self.on.fuel().draw(1)?;
            let (kind, word) = self.token(place);
            let Some(next) = self.next_beside(place) else {
                break;
            };
            // A pattern in brackets can hold names too.
            let is_name = kind == TokenKind::Name && word != words::UNDERSCORE;
            makes_names |= is_name || next > place + 2;
            place = next;
        }
        Ok((place, makes_names))
    }

    /// The body at `place` is a block when nothing goes on behind its `}`.
    fn body_kind(&self, place: u32, mode: Mode) -> NodeKind {
        if self.token_is(place, Operator::ThinArrow) {
            return NodeKind::Block;
        }
        if !self.token_is(place, Operator::BraceOpen) {
            return NodeKind::Condition;
        }
        let mate = self.on.tokens().mate[place as usize];
        let ends = match self.token(mate.saturating_add(1)) {
            (TokenKind::Operator, code) => {
                let is_header = mode == Mode::Header && code == Operator::BraceOpen.code();
                is_header
                    || matches!(
                        Operator::from_code(code),
                        Some(
                            Operator::Comma
                                | Operator::Semicolon
                                | Operator::ParenClose
                                | Operator::BracketClose
                                | Operator::BraceClose
                                | Operator::FatArrow
                        )
                    )
            }
            (TokenKind::Keyword, code) => code == Keyword::Else.code(),
            (TokenKind::End, _) => true,
            _ => false,
        };
        if ends {
            NodeKind::Block
        } else {
            NodeKind::Condition
        }
    }

    fn closure_body(&mut self, mode: Mode, body: NodeIndex) -> Done {
        let has_type = self.result()?.is_some();
        let is_block = self
            .on
            .node(body)
            .is_some_and(|node| node.kind == NodeKind::Block);
        let first = self.on.place();
        if is_block && self.on.is_operator(Operator::BraceOpen) {
            return self.block(Some(body));
        }
        if has_type {
            // Behind a type the language asks for a block.
            self.unexpected();
        }
        self.change(body, |node| node.token = first);
        self.value(mode, LiteralUse::Other)?;
        self.on.close(body);
        Ok(())
    }
}
