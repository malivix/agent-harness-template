//! `for`.

use super::super::super::answer::Reason;
use super::super::super::facts::{LiteralUse, Node, NodeKind, Operator, Rows};
use super::Go;
use super::statement::Simple;

impl Go<'_> {
    /// `for { }`, `for a { }`, `for i := 0; i < n; i++ { }` or `for k, v := range x { }`.
    pub(super) fn loop_(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Loop)?;
        self.reader.step()?;
        let is_header = std::mem::replace(&mut self.is_header, true);
        let loops = self.scope.loops;
        let has_test = self.loop_head()?;
        self.is_header = is_header;
        self.set_flags(node, if has_test { 0 } else { Node::ENDLESS });
        self.scope.loops = loops.saturating_add(1);
        self.block(Rows::default())?;
        self.scope.loops = loops;
        self.reader.close(node);
        Ok(())
    }

    /// False when nothing ends the loop.
    fn loop_head(&mut self) -> Result<bool, Reason> {
        if self.reader.is_operator(Operator::BraceOpen) {
            return Ok(false);
        }
        if !self.is_separator() {
            let calls = self.reader.tree().calls.len();
            let first = self.reader.open(NodeKind::Condition)?;
            let found = self.simple_statement(LiteralUse::Other)?;
            self.reader.close(first);
            if !self.is_separator() {
                match found {
                    Simple::Value => self.repeat_calls(calls)?,
                    Simple::Range => {}
                    Simple::Change => self.missing(),
                }
                return Ok(true);
            }
            // Only the separator shows that this was no condition.
            if let Some(first) = self.reader.node(first) {
                first.kind = NodeKind::Statement;
            }
        }
        self.reader.step()?;
        self.scope.loops = self.scope.loops.saturating_add(1);
        let has_test = !self.is_separator() && !self.reader.is_operator(Operator::BraceOpen);
        if has_test {
            self.loop_part(NodeKind::Condition, 0)?;
        }
        if self.is_separator() {
            self.reader.step()?;
            if !self.reader.is_operator(Operator::BraceOpen) {
                self.loop_part(NodeKind::Statement, Node::UPDATE)?;
            }
        }
        Ok(has_test)
    }

    fn loop_part(&mut self, kind: NodeKind, flags: u8) -> Result<(), Reason> {
        let node = self.reader.open(kind)?;
        self.set_flags(node, flags);
        self.simple_statement(LiteralUse::Other)?;
        self.reader.close(node);
        Ok(())
    }

    /// The calls from `first` on stand in the condition of a loop, so each round repeats them.
    fn repeat_calls(&mut self, first: usize) -> Result<(), Reason> {
        let count = self.reader.tree().calls.len().saturating_sub(first);
        self.reader.fuel().draw(count as u64)?;
        for call in self.reader.tree().calls.iter_mut().skip(first) {
            call.loop_depth = call.loop_depth.saturating_add(1);
        }
        Ok(())
    }
}
