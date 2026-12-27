//! What is written: the left side of `=`, and the names after `for`, `as` and `del`.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ItemKind, MemberKind, MemberMark, Node, NodeKind, Operator, TokenKind,
};
use super::Python;
use super::context::Scope;
use super::operators::{GOING_ON, OPENING, STARTING, has};
use super::target::Target;

impl Python<'_> {
    /// Targets with commas between them.
    pub(super) fn targets(&mut self, target: Target) -> Result<(), Reason> {
        loop {
            self.eat(Operator::Star)?;
            self.target(target)?;
            if !self.eat(Operator::Comma)? || !self.is_at_target() {
                return Ok(());
            }
        }
    }

    fn is_at_target(&self) -> bool {
        match self.reader.ahead(0) {
            (TokenKind::Name | TokenKind::Text, _) => true,
            (TokenKind::Operator, code) => has(STARTING, code),
            _ => false,
        }
    }

    /// One target: a name, a chain whose last part is written, or a group of targets.
    pub(super) fn target(&mut self, target: Target) -> Result<(), Reason> {
        if self.reader.kind() == TokenKind::Name && !self.goes_on_after(self.reader.place()) {
            return self.write_name(target);
        }
        let is_group =
            matches!(self.reader.ahead(0), (TokenKind::Operator, code) if has(OPENING, code));
        match self.reader.mate() {
            Some(end) if is_group && !self.goes_on_after(end) => {
                self.reader.enter()?;
                self.reader.step()?;
                if self.reader.place() < end {
                    self.targets(target)?;
                }
                self.leave_group(end)?;
                self.reader.leave();
                Ok(())
            }
            _ => self.part_of_value(target),
        }
    }

    /// A field or an element. Nothing else that is computed can be written.
    fn part_of_value(&mut self, target: Target) -> Result<(), Reason> {
        self.chain(Some(target))?;
        let last = self.reader.last() as usize;
        let is_field = self.reader.tokens().kind.get(last) == Some(&TokenKind::Name);
        if !is_field && !self.is_after(Operator::BracketClose) {
            self.unknown();
        }
        Ok(())
    }

    /// True when `.`, `(` or `[` follows this token.
    fn goes_on_after(&self, token: u32) -> bool {
        let tokens = self.reader.tokens();
        let next = token as usize + 1;
        tokens.kind.get(next) == Some(&TokenKind::Operator)
            && tokens
                .value
                .get(next)
                .is_some_and(|&code| has(GOING_ON, code))
    }

    /// Writes the node of a name and moves over it.
    pub(super) fn write_name(&mut self, target: Target) -> Result<(), Reason> {
        let name = self.reader.value();
        match target {
            Target::Delete => {}
            Target::Inner => {
                self.reader.leaf(NodeKind::Define)?;
            }
            Target::Update => {
                let node = self.reader.leaf(NodeKind::Assign)?;
                self.set_flag(node, Node::READS);
            }
            Target::Set | Target::Bind => {
                let is_new = self.names.make(name);
                self.reader.leaf(if is_new {
                    NodeKind::Define
                } else {
                    NodeKind::Assign
                })?;
                if target == Target::Set {
                    self.declare(name);
                }
            }
        }
        self.reader.step()
    }

    /// Adds the item or member that a name is, once.
    pub(super) fn declare(&mut self, name: u32) {
        let place = self.reader.place();
        let scope = self.context.scope;
        if scope == Scope::Function || !self.fields.make(name) {
            return;
        }
        match scope {
            Scope::Function => {}
            Scope::Class => self.members.push(MemberMark {
                name: place,
                written: None,
                kind: MemberKind::Field,
            }),
            Scope::Module => {
                let kind = if is_constant(self.reader.text(place)) {
                    ItemKind::Constant
                } else {
                    ItemKind::Variable
                };
                self.add_item(place, kind);
            }
        }
    }
}

/// By convention a name in capitals never changes.
fn is_constant(name: &[u8]) -> bool {
    name.iter().any(u8::is_ascii_uppercase) && !name.iter().any(u8::is_ascii_lowercase)
}
