//! `switch` and its arms.

use super::super::super::answer::Reason;
use super::super::super::facts::{Keyword, LiteralUse, Node, NodeKind, Operator};
use super::Script;
use super::item::Context;

impl Script<'_> {
    /// False when control never passes it: there is a `default`, no arm breaks out, and the last
    /// one ends elsewhere.
    pub(super) fn switch(&mut self) -> Result<bool, Reason> {
        let node = self.reader.open(NodeKind::Switch)?;
        self.reader.step()?;
        self.condition()?;
        let had_break = std::mem::replace(&mut self.scope.has_break, false);
        let (mut arms, mut has_default, mut passes) = (0_u16, false, true);
        if !self.reader.is_operator(Operator::BraceOpen) {
            self.unknown_here();
        } else if let Some(mate) = self.enter_group()? {
            while self.reader.place() < mate {
                let since = self.reader.place();
                let kind = match self.reader.keyword() {
                    Some(Keyword::Case) => NodeKind::Arm,
                    Some(Keyword::Default) => NodeKind::DefaultArm,
                    _ => break,
                };
                has_default |= kind == NodeKind::DefaultArm;
                arms = arms.saturating_add(1);
                passes = self.arm(kind, mate)?;
                self.reader.moved(since)?;
            }
            self.leave_group(mate)?;
        }
        self.reader.close(node);
        if let Some(node) = self.reader.node(node) {
            node.count = arms;
        }
        let has_break = std::mem::replace(&mut self.scope.has_break, had_break);
        Ok(passes || has_break || !has_default)
    }

    fn arm(&mut self, kind: NodeKind, mate: u32) -> Result<bool, Reason> {
        let node = self.reader.open(kind)?;
        self.reader.step()?;
        if kind == NodeKind::Arm {
            let pattern = self.reader.open(NodeKind::Condition)?;
            self.expression(Context::used(LiteralUse::Pattern))?;
            while self.reader.eat_operator(Operator::Comma)? {
                self.expression(Context::PLAIN)?;
            }
            self.reader.close(pattern);
        }
        self.expect(Operator::Colon)?;
        let block = self.reader.open(NodeKind::Block)?;
        let mut passes = true;
        while self.reader.place() < mate
            && !self.reader.is_keyword(Keyword::Case)
            && !self.reader.is_keyword(Keyword::Default)
        {
            let since = self.reader.place();
            passes &= self.statement()?;
            self.reader.moved(since)?;
        }
        self.reader.close(block);
        self.reader.close(node);
        let goes_on = passes && self.reader.place() < mate;
        if let Some(node) = self.reader.node(node) {
            node.count = 1;
            node.flags = if goes_on { Node::FALLS_THROUGH } else { 0 };
        }
        Ok(passes)
    }
}
