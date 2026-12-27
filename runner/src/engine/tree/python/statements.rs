//! One statement of any kind, with its decorators.

use super::super::super::answer::Reason;
use super::super::super::facts::{Keyword, NodeKind, Operator, ParameterKind, TokenKind};
use super::{MATCH, Python};

impl Python<'_> {
    pub(super) fn statement(&mut self) -> Result<(), Reason> {
        match self.reader.ahead(0) {
            (TokenKind::Keyword, _) => {}
            (TokenKind::Operator, _) if self.is(Operator::At) => return self.decorated(),
            (TokenKind::LineEnd, _) => return self.reader.step(),
            (TokenKind::Indent, _) => return self.stray_block(),
            // The loop around it makes a gap of what does not move.
            (TokenKind::Dedent, _) => return Ok(()),
            MATCH if self.is_switch()? => return self.switch(),
            _ => return self.line(),
        }
        match self.reader.keyword() {
            Some(Keyword::If) => self.branches(),
            Some(Keyword::For) => self.for_loop(),
            Some(Keyword::While) => self.while_loop(),
            Some(Keyword::Try) => self.guarded(),
            Some(Keyword::With) => self.with(),
            Some(Keyword::Def) => self.function(ParameterKind::Receiver),
            Some(Keyword::Class) => self.class(),
            Some(Keyword::Async) => self.waiting(),
            _ => self.line(),
        }
    }

    /// `async` before `def`, `for` or `with`.
    fn waiting(&mut self) -> Result<(), Reason> {
        match self.reader.ahead(1) {
            (TokenKind::Keyword, code) if code == Keyword::Def.code() => {
                self.function(ParameterKind::Receiver)
            }
            (TokenKind::Keyword, code) if code == Keyword::For.code() => {
                self.reader.step()?;
                self.for_loop()
            }
            (TokenKind::Keyword, code) if code == Keyword::With.code() => {
                self.reader.step()?;
                self.with()
            }
            _ => self.end_line(),
        }
    }

    /// `@decorator` lines and the function or class below them. The decorators belong to the
    /// code around it.
    fn decorated(&mut self) -> Result<(), Reason> {
        let mut leading = ParameterKind::Receiver;
        while self.is(Operator::At) {
            self.reader.step()?;
            let name = self.reader.place();
            self.below(NodeKind::Statement, |own| own.expression().map(drop))?;
            if self.reader.last() == name && self.reader.text(name) == b"staticmethod" {
                leading = ParameterKind::Needed;
            }
            self.end_line()?;
        }
        match self.reader.keyword() {
            Some(Keyword::Def) => self.function(leading),
            Some(Keyword::Async) if self.is_async_def() => self.function(leading),
            Some(Keyword::Class) => self.class(),
            _ => {
                self.unknown();
                Ok(())
            }
        }
    }

    fn is_async_def(&self) -> bool {
        self.reader.ahead(1) == (TokenKind::Keyword, Keyword::Def.code())
    }

    /// A deeper line that no colon asked for.
    fn stray_block(&mut self) -> Result<(), Reason> {
        self.unknown();
        self.reader.step()?;
        self.reader.enter()?;
        self.below(NodeKind::Block, Self::statements)?;
        self.reader.leave();
        Ok(())
    }
}
