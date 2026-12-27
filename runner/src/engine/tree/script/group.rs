//! Lists of expressions, with and without brackets.

use super::super::super::answer::Reason;
use super::super::super::facts::{LiteralUse, NodeKind, Operator};
use super::Script;
use super::item::Context;

impl Script<'_> {
    /// `a, b, c`.
    pub(super) fn expressions(&mut self) -> Result<(), Reason> {
        loop {
            self.expression(Context::PLAIN)?;
            if !self.reader.eat_operator(Operator::Comma)? {
                return Ok(());
            }
        }
    }

    /// The head of an `if`, a loop or a `switch` as a `Condition`: `( ... )`.
    pub(super) fn condition(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Condition)?;
        if !self.reader.is_operator(Operator::ParenOpen) {
            self.unknown_here();
        } else if let Some(mate) = self.enter_group()? {
            self.expressions()?;
            self.leave_group(mate)?;
        }
        self.reader.close(node);
        Ok(())
    }

    /// The index in `a[i]`, or a computed name such as `[Symbol.iterator]`.
    pub(super) fn index(&mut self) -> Result<(), Reason> {
        let Some(mate) = self.enter_group()? else {
            return Ok(());
        };
        self.expression(Context::used(LiteralUse::Key))?;
        while self.reader.eat_operator(Operator::Comma)? {
            self.expression(Context::PLAIN)?;
        }
        self.leave_group(mate)
    }

    /// `[a, , ...b]`.
    pub(super) fn array(&mut self) -> Result<(), Reason> {
        let Some(mate) = self.enter_group()? else {
            return Ok(());
        };
        while self.reader.place() < mate {
            if self.reader.eat_operator(Operator::Comma)? {
                continue;
            }
            self.reader.eat_operator(Operator::Ellipsis)?;
            let since = self.reader.place();
            self.expression(Context::used(LiteralUse::Built))?;
            if self.reader.place() < mate && !self.reader.is_operator(Operator::Comma) {
                self.unknown_here();
            }
            self.reader.moved(since)?;
        }
        self.leave_group(mate)
    }
}
