//! `match` and its cases.

use super::super::super::answer::Reason;
use super::super::super::facts::{Keyword, NodeKind, Operator, TokenKind};
use super::{CASE, Python};

impl Python<'_> {
    /// `match` is a name like any other, unless its line ends with a colon and the next one is
    /// deeper and starts with `case`.
    pub(super) fn is_switch(&mut self) -> Result<bool, Reason> {
        let tokens = self.reader.tokens();
        let first = self.reader.place();
        let mut place = first + 1;
        let mut looks = 0;
        while let Some(kind) = tokens.kind.get(place as usize) {
            if matches!(kind, TokenKind::LineEnd | TokenKind::End) {
                break;
            }
            looks += 1;
            let mate = self.mate_of(place);
            place = if mate > place && (mate as usize) < tokens.len() {
                mate + 1
            } else {
                place + 1
            };
        }
        self.reader.fuel().draw(looks)?;
        let at = |token: u32| {
            let index = token as usize;
            tokens
                .kind
                .get(index)
                .copied()
                .zip(tokens.value.get(index).copied())
        };
        Ok(place > first + 2
            && at(place - 1) == Some((TokenKind::Operator, Operator::Colon.code()))
            && at(place + 1).is_some_and(|(kind, _)| kind == TokenKind::Indent)
            && at(place + 2) == Some(CASE))
    }

    /// The whole `match`. [`Python::is_switch`] was true.
    pub(super) fn switch(&mut self) -> Result<(), Reason> {
        self.reader.enter()?;
        let node = self.reader.open(NodeKind::Switch)?;
        self.reader.step()?;
        self.below(NodeKind::Condition, |own| own.values().map(drop))?;
        if !self.eat(Operator::Colon)? {
            self.unknown();
        }
        self.end_line()?;
        if self.reader.kind() == TokenKind::Indent {
            self.reader.step()?;
        }
        let mut count = 0;
        while self.reader.ahead(0) == CASE {
            self.arm()?;
            count += 1;
        }
        self.reader.close(node);
        self.set_count(node, count);
        // Anything else in here is no case. It is read as statements behind a gap.
        if !matches!(self.reader.kind(), TokenKind::Dedent | TokenKind::End) {
            self.unknown();
        }
        self.statements()?;
        self.reader.leave();
        Ok(())
    }

    /// `case pattern if guard:` with its block.
    fn arm(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Arm)?;
        self.reader.step()?;
        let mut is_default = false;
        let mut count = 0;
        self.below(NodeKind::Condition, |own| {
            let pattern = own.patterns()?;
            is_default = pattern.takes_all;
            count = pattern.choices;
            if own.reader.eat_keyword(Keyword::If)? {
                is_default = false;
                own.expression()?;
            }
            Ok(())
        })?;
        self.block(0)?;
        self.reader.close(node);
        self.set_count(node, count);
        if is_default && let Some(node) = self.reader.node(node) {
            node.kind = NodeKind::DefaultArm;
        }
        Ok(())
    }
}
