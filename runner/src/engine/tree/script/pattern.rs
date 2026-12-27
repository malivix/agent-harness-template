//! What stands on the left of `=`: a name, or a pattern with names inside.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    Access, ItemKind, LiteralUse, Node, NodeKind, Operator, TokenKind, Visibility,
};
use super::Script;
use super::item::Context;
use super::word::Word;

/// What happens to the names of a pattern.
#[derive(Clone, Copy, Debug)]
pub(super) struct Target {
    /// `Define` or `Assign`.
    node: NodeKind,
    /// Each name is also an item of this kind.
    item: Option<(ItemKind, Visibility)>,
}

impl Target {
    /// Names that a function, a loop or a handler makes.
    pub(super) const LOCAL: Self = Self {
        node: NodeKind::Define,
        item: None,
    };
    /// Names that are written again.
    pub(super) const WRITTEN: Self = Self {
        node: NodeKind::Assign,
        item: None,
    };

    pub(super) const fn item(kind: ItemKind, visibility: Visibility) -> Self {
        Self {
            node: NodeKind::Define,
            item: Some((kind, visibility)),
        }
    }
}

impl Script<'_> {
    /// Moves over a name or a pattern and writes a node for each name.
    pub(super) fn target(&mut self, target: Target) -> Result<(), Reason> {
        self.reader.enter()?;
        let is_written = target.node == NodeKind::Assign;
        if self.reader.kind() == TokenKind::Name && (!is_written || self.is_lone_name()) {
            self.name(target)?;
        } else if is_written && !self.is_lone_pattern() {
            // `[a.b, c[0], {}.d] = list`.
            let base = self.segments.len();
            let operand = self.operand(Context::PLAIN)?;
            self.write(operand.written, Access::Write)?;
            self.segments.truncate(base);
        } else if self.reader.is_operator(Operator::BraceOpen) {
            self.object_pattern(target)?;
        } else if self.reader.is_operator(Operator::BracketOpen) {
            self.array_pattern(target)?;
        } else {
            self.unknown_here();
        }
        self.reader.leave();
        Ok(())
    }

    /// Writes the name here and moves over it. The result is its item.
    pub(super) fn name(&mut self, target: Target) -> Result<Option<u32>, Reason> {
        let place = self.reader.place();
        let item = target
            .item
            .map(|(kind, visibility)| self.item(place, kind, visibility));
        self.reader.leaf(target.node)?;
        self.reader.step()?;
        Ok(item)
    }

    /// Writes that a name gets a new value. Its token stands before the next one.
    pub(super) fn assign(&mut self, name: u32, access: Access) -> Result<(), Reason> {
        let node = self.reader.leaf(NodeKind::Assign)?;
        if let Some(node) = self.reader.node(node) {
            node.token = name;
            node.flags = if access == Access::Write {
                0
            } else {
                Node::READS
            };
        }
        Ok(())
    }

    /// The name here is the whole target and not the start of `a.b`.
    fn is_lone_name(&self) -> bool {
        self.ends_target(self.reader.place() + 1)
    }

    /// The bracket here is a pattern and not the start of `{ ... }.b`.
    fn is_lone_pattern(&self) -> bool {
        let is_open = self.reader.is_operator(Operator::BraceOpen)
            || self.reader.is_operator(Operator::BracketOpen);
        is_open && (self.reader.mate()).is_none_or(|mate| self.ends_target(mate + 1))
    }

    fn ends_target(&self, token: u32) -> bool {
        let next = self.token(token);
        let is_end = |operator| next == super::operator_token(operator);
        is_end(Operator::Comma)
            || is_end(Operator::Equal)
            || is_end(Operator::BracketClose)
            || is_end(Operator::BraceClose)
            || next.0 == TokenKind::Keyword
            || Word::of(next) == Some(Word::Of)
    }

    fn default_value(&mut self) -> Result<(), Reason> {
        if self.reader.eat_operator(Operator::Equal)? {
            self.expression(Context::used(LiteralUse::Built))?;
        }
        Ok(())
    }

    fn array_pattern(&mut self, target: Target) -> Result<(), Reason> {
        let Some(mate) = self.enter_group()? else {
            return Ok(());
        };
        while self.reader.place() < mate {
            if self.reader.eat_operator(Operator::Comma)? {
                continue;
            }
            let since = self.reader.place();
            self.reader.eat_operator(Operator::Ellipsis)?;
            self.target(target)?;
            self.default_value()?;
            self.reader.moved(since)?;
        }
        self.leave_group(mate)
    }

    fn object_pattern(&mut self, target: Target) -> Result<(), Reason> {
        let Some(mate) = self.enter_group()? else {
            return Ok(());
        };
        while self.reader.place() < mate {
            if self.reader.eat_operator(Operator::Comma)? {
                continue;
            }
            let since = self.reader.place();
            let is_short = self.reader.kind() == TokenKind::Name
                && !self.is_operator_ahead(1, Operator::Colon);
            if is_short {
                self.mark_field(self.reader.place());
                self.name(target)?;
            } else {
                if !self.reader.eat_operator(Operator::Ellipsis)? {
                    self.member_name()?;
                    self.expect(Operator::Colon)?;
                }
                self.target(target)?;
            }
            self.default_value()?;
            self.reader.moved(since)?;
        }
        self.leave_group(mate)
    }
}
