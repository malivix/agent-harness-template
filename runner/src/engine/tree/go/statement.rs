//! Statements.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    Access, Keyword, LiteralUse, Node, NodeIndex, NodeKind, Operator, Rows, TokenKind,
};
use super::Go;
use super::expression::Form;

/// What a simple statement is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Simple {
    /// One expression. Only this can be a condition.
    Value,
    /// `range x`, also with names before it.
    Range,
    /// An assignment, a send or `x++`.
    Change,
}

impl Go<'_> {
    /// `{ ... }`. The names of `made` are made at its start. `None`, and a gap, when no brace is
    /// here.
    pub(super) fn block(&mut self, made: Rows) -> Result<Option<NodeIndex>, Reason> {
        let is_open = self.reader.is_operator(Operator::BraceOpen);
        if !is_open || self.reader.mate().is_none() {
            self.open_group()?;
            return Ok(None);
        }
        self.reader.enter()?;
        let node = self.reader.open(NodeKind::Block)?;
        self.made_names(made)?;
        if let Some(end) = self.open_group()? {
            self.statements(end)?;
            self.close_group(end)?;
        }
        self.reader.close(node);
        self.reader.leave();
        Ok(Some(node))
    }

    /// Reads up to `end`, or up to the next arm of a `switch`.
    pub(super) fn statements(&mut self, end: u32) -> Result<(), Reason> {
        while self.reader.place() < end && !self.is_arm() {
            let since = self.reader.place();
            if self.is_separator() {
                self.reader.step()?;
                continue;
            }
            self.statement()?;
            self.end_statement()?;
            self.reader.moved(since)?;
        }
        Ok(())
    }

    fn statement(&mut self) -> Result<(), Reason> {
        let colon = (TokenKind::Operator, Operator::Colon.code());
        while self.reader.kind() == TokenKind::Name && self.reader.ahead(1) == colon {
            self.reader.step()?;
            self.reader.step()?;
        }
        // A label can stand before the end of a block.
        if self.is_stop() {
            return Ok(());
        }
        if self.reader.is_operator(Operator::BraceOpen) {
            self.block(Rows::default())?;
            return Ok(());
        }
        match self.reader.keyword() {
            Some(Keyword::If) => self.if_chain(),
            Some(Keyword::For) => self.loop_(),
            Some(Keyword::Switch | Keyword::Select) => self.switch(),
            Some(Keyword::Return) => self.return_(),
            Some(Keyword::Break) => self.jump(NodeKind::Break),
            Some(Keyword::Continue) => self.jump(NodeKind::Continue),
            _ => {
                if self.declaration()? {
                    return Ok(());
                }
                self.other_statement()
            }
        }
    }

    fn other_statement(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Statement)?;
        match self.reader.keyword() {
            Some(Keyword::Fallthrough) => self.reader.step()?,
            Some(Keyword::Goto) => {
                self.reader.step()?;
                self.expect_name()?;
            }
            Some(Keyword::Go | Keyword::Defer) => {
                self.reader.step()?;
                if self.expression(LiteralUse::Other)?.form != Form::Other {
                    // It must be a call.
                    self.missing();
                }
            }
            _ => {
                self.simple_statement(LiteralUse::Other)?;
            }
        }
        self.reader.close(node);
        Ok(())
    }

    fn return_(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Return)?;
        self.reader.step()?;
        if !self.is_stop() {
            self.expressions()?;
        }
        self.reader.close(node);
        Ok(())
    }

    /// `break` or `continue`, with or without a label.
    fn jump(&mut self, kind: NodeKind) -> Result<(), Reason> {
        let node = self.reader.leaf(kind)?;
        self.reader.step()?;
        if self.reader.kind() == TokenKind::Name {
            self.set_flags(node, Node::LABELED);
            self.reader.step()?;
        }
        Ok(())
    }

    /// `if` with all of its `else if`. Each one lies in the one before it, and they end together.
    fn if_chain(&mut self) -> Result<(), Reason> {
        let base = self.chain.len();
        let mut flags = 0;
        loop {
            let node = self.reader.open(NodeKind::If)?;
            self.set_flags(node, flags);
            self.chain.push(node);
            self.reader.step()?;
            self.condition()?;
            self.block(Rows::default())?;
            if !self.reader.eat_keyword(Keyword::Else)? {
                break;
            }
            if !self.reader.is_keyword(Keyword::If) {
                if let Some(block) = self.block(Rows::default())? {
                    self.set_flags(block, Node::ELSE);
                }
                break;
            }
            flags = Node::CHAINED;
        }
        while self.chain.len() > base {
            if let Some(node) = self.chain.pop() {
                self.reader.close(node);
            }
        }
        Ok(())
    }

    /// The head of an `if` or `switch`: `x := f(); x > 0`.
    pub(super) fn condition(&mut self) -> Result<(), Reason> {
        let is_header = std::mem::replace(&mut self.is_header, true);
        let node = self.reader.open(NodeKind::Condition)?;
        let mut tested = Simple::Value;
        if !self.is_separator() {
            tested = self.simple_statement(LiteralUse::Other)?;
        }
        if self.is_separator() {
            self.reader.step()?;
            tested = Simple::Value;
            if !self.reader.is_operator(Operator::BraceOpen) {
                tested = self.simple_statement(LiteralUse::Other)?;
            }
        }
        // `switch y := x.(type)` is the only one that gives a name in this place.
        if tested != Simple::Value && !self.is_type_switch {
            self.missing();
        }
        self.reader.close(node);
        self.is_header = is_header;
        Ok(())
    }

    /// An expression, an assignment, `c <- x`, `x++` or `range x`.
    pub(super) fn simple_statement(&mut self, usage: LiteralUse) -> Result<Simple, Reason> {
        if self.reader.eat_keyword(Keyword::Range)? {
            self.expression(LiteralUse::Other)?;
            return Ok(Simple::Range);
        }
        let base = self.targets.len();
        loop {
            let value = self.expression(usage)?;
            self.targets.push(value.form);
            if !self.reader.eat_operator(Operator::Comma)? {
                break;
            }
        }
        let found = self.assignment(base)?;
        if found == Simple::Value && self.targets.len() > base + 1 {
            // `a, b` alone is no statement.
            self.missing();
        }
        self.targets.truncate(base);
        Ok(found)
    }

    /// What follows the left sides, which are the targets from `base` on.
    fn assignment(&mut self, base: usize) -> Result<Simple, Reason> {
        let Some(operator) = self.reader.operator() else {
            return Ok(Simple::Value);
        };
        let is_step = matches!(operator, Operator::Increment | Operator::Decrement);
        if operator == Operator::Define {
            self.write_targets(base, NodeKind::Define, Access::Write)?;
        } else if operator == Operator::Equal {
            self.write_targets(base, NodeKind::Assign, Access::Write)?;
        } else if is_step || is_compound(operator) {
            self.write_targets(base, NodeKind::Assign, Access::ReadWrite)?;
        } else if operator != Operator::Channel {
            return Ok(Simple::Value);
        }
        self.reader.step()?;
        if is_step {
            return Ok(Simple::Change);
        }
        if self.reader.eat_keyword(Keyword::Range)? {
            self.expression(LiteralUse::Other)?;
            return Ok(Simple::Range);
        }
        self.expressions()?;
        Ok(Simple::Change)
    }

    fn write_targets(&mut self, base: usize, kind: NodeKind, access: Access) -> Result<(), Reason> {
        let flags = if access == Access::ReadWrite {
            Node::READS
        } else {
            0
        };
        for place in base..self.targets.len() {
            let target = self.targets[place];
            if let Form::Name(name) = target {
                self.name_node(kind, name, flags)?;
            } else if let Form::Field(row) = target {
                let uses = &mut self.reader.tree().field_uses;
                if let Some(own) = uses.get_mut(row as usize) {
                    own.access = access;
                }
            }
        }
        Ok(())
    }

    /// One expression or more, with commas between them.
    pub(super) fn expressions(&mut self) -> Result<(), Reason> {
        loop {
            self.expression(LiteralUse::Other)?;
            if !self.reader.eat_operator(Operator::Comma)? {
                return Ok(());
            }
        }
    }

    pub(super) fn set_flags(&mut self, node: NodeIndex, flags: u8) {
        if let Some(node) = self.reader.node(node) {
            node.flags = flags;
        }
    }
}

/// True for `+=` and all others of its kind.
fn is_compound(operator: Operator) -> bool {
    matches!(
        operator,
        Operator::PlusEqual
            | Operator::MinusEqual
            | Operator::StarEqual
            | Operator::SlashEqual
            | Operator::PercentEqual
            | Operator::BitAndEqual
            | Operator::BitOrEqual
            | Operator::CaretEqual
            | Operator::ShiftLeftEqual
            | Operator::ShiftRightEqual
            | Operator::AndNotEqual
    )
}
