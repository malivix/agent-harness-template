//! Blocks, and the statements that branch, repeat, guard or hold a resource.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ImportKind, Keyword, Node, NodeIndex, NodeKind, Operator, TokenKind,
};
use super::target::Target;
use super::{ELSE, Python};

impl Python<'_> {
    /// A colon with the block behind it, below a node of its own.
    pub(super) fn block(&mut self, flags: u8) -> Result<(), Reason> {
        let block = self.reader.open(NodeKind::Block)?;
        self.set_flag(block, flags);
        self.body(block)
    }

    /// A colon with the block behind it, below `block`, which it closes. It takes a level.
    pub(super) fn body(&mut self, block: NodeIndex) -> Result<(), Reason> {
        self.reader.enter()?;
        if !self.eat(Operator::Colon)? {
            // What stands before the colon was not understood. The block is still one.
            let first = self.reader.place();
            self.unknown();
            while !self.is(Operator::Colon) && !self.is_at_line_end() {
                self.reader.skip_group()?;
            }
            self.gap(first, self.reader.last().max(first));
            self.eat(Operator::Colon)?;
        }
        self.end = self.reader.last();
        if self.reader.kind() != TokenKind::LineEnd {
            self.line()?;
        } else if self.reader.ahead(1).0 == TokenKind::Indent {
            self.reader.step()?;
            self.reader.step()?;
            self.statements()?;
        } else {
            // The colon promised a block.
            self.unknown();
            self.reader.step()?;
        }
        self.reader.close(block);
        self.reader.leave();
        Ok(())
    }

    /// The statements of a block and its end.
    pub(super) fn statements(&mut self) -> Result<(), Reason> {
        while !matches!(self.reader.kind(), TokenKind::Dedent | TokenKind::End) {
            let since = self.reader.place();
            self.statement()?;
            self.reader.moved(since)?;
        }
        if self.reader.kind() == TokenKind::Dedent {
            self.reader.step()?;
        }
        Ok(())
    }

    /// `if`, `elif` and `else`.
    pub(super) fn branches(&mut self) -> Result<(), Reason> {
        let first = self.reader.open(NodeKind::If)?;
        self.branch()?;
        let mut chained = Vec::new();
        while self.reader.is_keyword(Keyword::Elif) {
            let next = self.reader.open(NodeKind::If)?;
            self.set_flag(next, Node::CHAINED);
            chained.push(next);
            self.branch()?;
        }
        self.otherwise()?;
        for branch in chained.into_iter().rev() {
            self.reader.close(branch);
        }
        self.reader.close(first);
        Ok(())
    }

    /// A word, its condition and the block.
    fn branch(&mut self) -> Result<(), Reason> {
        self.reader.step()?;
        let first = self.reader.place();
        self.below(NodeKind::Condition, |own| own.expression().map(drop))?;
        let before = self.context.imports;
        if self.is_type_checking(first) {
            self.context.imports = ImportKind::TypeOnly;
        }
        self.block(0)?;
        self.context.imports = before;
        Ok(())
    }

    /// True when the condition from `first` to here is `TYPE_CHECKING` or `typing.TYPE_CHECKING`.
    fn is_type_checking(&self, first: u32) -> bool {
        let last = self.reader.last();
        let is_path = last == first || last == first + 2;
        is_path && self.reader.text(last) == b"TYPE_CHECKING"
    }

    fn otherwise(&mut self) -> Result<(), Reason> {
        if self.reader.eat_keyword(Keyword::Else)? {
            self.block(ELSE)?;
        }
        Ok(())
    }

    pub(super) fn while_loop(&mut self) -> Result<(), Reason> {
        self.below(NodeKind::Loop, |own| {
            own.reader.step()?;
            own.in_loop(|inner| {
                inner.below(NodeKind::Condition, |head| head.expression().map(drop))?;
                inner.block(0)
            })?;
            own.otherwise()
        })?;
        Ok(())
    }

    pub(super) fn for_loop(&mut self) -> Result<(), Reason> {
        self.below(NodeKind::Loop, |own| {
            own.reader.step()?;
            own.below(NodeKind::Condition, |head| {
                head.targets(Target::Bind)?;
                if !head.reader.eat_keyword(Keyword::In)? {
                    head.unknown();
                }
                head.values().map(drop)
            })?;
            own.in_loop(|inner| inner.block(0))?;
            own.otherwise()
        })?;
        Ok(())
    }

    /// Reads what runs in each round.
    fn in_loop(
        &mut self,
        read: impl FnOnce(&mut Self) -> Result<(), Reason>,
    ) -> Result<(), Reason> {
        let before = self.context.loops;
        self.context.loops = before.saturating_add(1);
        read(self)?;
        self.context.loops = before;
        Ok(())
    }

    /// `try` with its handlers, `else` and `finally`.
    pub(super) fn guarded(&mut self) -> Result<(), Reason> {
        self.below(NodeKind::Try, |own| {
            own.reader.step()?;
            own.block(0)?;
            let mut is_guarded = false;
            while own.reader.is_keyword(Keyword::Except) {
                is_guarded = true;
                own.handler()?;
            }
            own.otherwise()?;
            if own.reader.is_keyword(Keyword::Finally) {
                is_guarded = true;
                own.below(NodeKind::Finally, |last| {
                    last.reader.step()?;
                    last.block(0)
                })?;
            }
            if !is_guarded {
                own.unknown();
            }
            Ok(())
        })?;
        Ok(())
    }

    /// `except A, B as name:`.
    fn handler(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Handler)?;
        self.reader.step()?;
        self.eat(Operator::Star)?;
        if !self.is(Operator::Colon) {
            let mut count = 0;
            self.below(NodeKind::Condition, |own| {
                let first = own.reader.place();
                own.values()?;
                count = own.count_types(first)?;
                if own.reader.eat_keyword(Keyword::As)? {
                    own.handler_name()?;
                }
                Ok(())
            })?;
            self.set_count(node, count);
        }
        self.block(0)?;
        self.reader.close(node);
        Ok(())
    }

    /// The name goes away with its handler, so each one is made anew.
    fn handler_name(&mut self) -> Result<(), Reason> {
        if self.reader.kind() != TokenKind::Name {
            self.unknown();
            return Ok(());
        }
        let name = self.reader.value();
        self.names.make(name);
        self.write_name(Target::Inner)
    }

    /// The types from `first` to here: one, or those with commas between them.
    fn count_types(&mut self, first: u32) -> Result<u32, Reason> {
        let end = self.reader.place();
        let is_group = self.mate_of(first) == end - 1;
        let (mut place, end) = if is_group {
            (first + 1, end - 1)
        } else {
            (first, end)
        };
        self.reader.fuel().draw(u64::from(end - place))?;
        let mut count = 0;
        let mut is_new = true;
        while place < end {
            let is_comma = self.is_at(place, Operator::Comma);
            count += u32::from(is_new && !is_comma);
            is_new = is_comma;
            let mate = self.mate_of(place);
            place = if mate > place && mate < end {
                mate + 1
            } else {
                place + 1
            };
        }
        Ok(count)
    }

    /// `with a as b, c as d:`. The head is a statement, and the block stands behind it.
    pub(super) fn with(&mut self) -> Result<(), Reason> {
        self.below(NodeKind::Statement, |own| {
            own.reader.step()?;
            match own.reader.mate() {
                Some(end) if own.is(Operator::ParenOpen) && own.is_at(end + 1, Operator::Colon) => {
                    own.reader.step()?;
                    // `with ():` takes the empty tuple.
                    if own.reader.place() < end {
                        own.resources()?;
                    }
                    own.leave_group(end)
                }
                _ => own.resources(),
            }
        })?;
        self.block(0)
    }

    fn resources(&mut self) -> Result<(), Reason> {
        if self.reader.is_keyword(Keyword::Yield) {
            return self.values().map(drop);
        }
        loop {
            let calls = self.reader.tree().calls.len();
            self.eat(Operator::Star)?;
            self.expression()?;
            self.clauses(calls)?;
            if self.reader.eat_keyword(Keyword::As)? {
                self.target(Target::Bind)?;
            }
            if !self.eat(Operator::Comma)? || !self.is_at_expression() {
                return Ok(());
            }
        }
    }
}
