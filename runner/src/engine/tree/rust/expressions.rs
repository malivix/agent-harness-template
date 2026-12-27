//! Expressions: operands with operators between them, as one flat row. The order of the
//! operators changes no node, so their ranks are not needed.

use super::super::super::facts::{
    Access, Keyword, LiteralUse, Node, NodeKind, Operator, TokenKind,
};
use super::super::usage::{Side, usage_between};
use super::operand::{Form, Operand};
use super::{Done, Reader, words};

/// Where an expression stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Mode {
    Plain,
    /// Before the block of an `if`, `match` or loop: `name {` starts no value.
    Header,
    /// At the start of a statement: `name! {}` ends it.
    Statement,
}

/// What an operator does with the values beside it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Act {
    Logic(NodeKind),
    /// With the flags of its node.
    Write(u8),
    Compare,
    Range,
    Other,
}

impl Act {
    fn side(self) -> Side {
        match self {
            Self::Compare => Side::Compares,
            Self::Logic(_) | Self::Write(_) => Side::Parts,
            Self::Range | Self::Other => Side::Joins,
        }
    }
}

/// What the operator does with a literal beside it. `None` when it stands between no values.
pub(super) fn side(operator: Option<Operator>) -> Option<Side> {
    act(operator).map(Act::side)
}

fn act(operator: Option<Operator>) -> Option<Act> {
    match operator {
        Some(Operator::And) => Some(Act::Logic(NodeKind::And)),
        Some(Operator::Or) => Some(Act::Logic(NodeKind::Or)),
        Some(Operator::Equal) => Some(Act::Write(0)),
        Some(
            Operator::PlusEqual
            | Operator::MinusEqual
            | Operator::StarEqual
            | Operator::SlashEqual
            | Operator::PercentEqual
            | Operator::BitAndEqual
            | Operator::BitOrEqual
            | Operator::CaretEqual
            | Operator::ShiftLeftEqual
            | Operator::ShiftRightEqual,
        ) => Some(Act::Write(Node::READS)),
        Some(
            Operator::Same
            | Operator::Different
            | Operator::Less
            | Operator::LessOrEqual
            | Operator::Greater
            | Operator::GreaterOrEqual,
        ) => Some(Act::Compare),
        Some(Operator::Range | Operator::RangeInclusive | Operator::Ellipsis) => Some(Act::Range),
        Some(
            Operator::Plus
            | Operator::Minus
            | Operator::Star
            | Operator::Slash
            | Operator::Percent
            | Operator::BitAnd
            | Operator::BitOr
            | Operator::Caret
            | Operator::ShiftLeft
            | Operator::ShiftRight,
        ) => Some(Act::Other),
        _ => None,
    }
}

impl Reader<'_> {
    /// Reads an expression that must be here.
    pub(super) fn value(&mut self, mode: Mode, usage: LiteralUse) -> Done {
        let before = self.names.len();
        let value = self.expression(mode, usage)?;
        self.names.truncate(before);
        if value.form == Form::Absent {
            self.unexpected();
        }
        Ok(())
    }

    /// Reads an expression. When it is one operand, the names of its chain stay in `names`, and
    /// the caller takes them off.
    pub(super) fn expression(&mut self, mode: Mode, usage: LiteralUse) -> Done<Operand> {
        self.on.enter()?;
        let before = self.names.len();
        let mut left = self.operand(mode, usage)?;
        let is_whole = mode == Mode::Statement && left.form == Form::Block;
        if left.form != Form::Absent && !is_whole {
            let first = self.on.place();
            self.operators(left, mode)?;
            if self.on.place() > first {
                self.names.truncate(before);
                left = Operand::new(left.first, Form::Other);
            }
        }
        self.on.leave();
        Ok(left)
    }

    /// Goes on after a value that was read as a block.
    pub(super) fn rest_of_expression(&mut self, left: Operand, mode: Mode) -> Done {
        self.on.enter()?;
        let before = self.names.len();
        let left = self.postfix(left, before)?;
        self.operators(left, mode)?;
        self.names.truncate(before);
        self.on.leave();
        Ok(())
    }

    /// Reads operators and the operands behind them, as long as they come.
    fn operators(&mut self, left: Operand, mode: Mode) -> Done {
        let mode = if mode == Mode::Statement {
            Mode::Plain
        } else {
            mode
        };
        let mut left = left;
        let (mut run, mut last) = (None, None);
        while let Some(act) = self.next_act() {
            let before = self.names.len();
            let side = Some(act.side());
            self.settle(left, usage_between(last, side, LiteralUse::Other));
            last = side;
            match act {
                Act::Logic(kind) => {
                    let node = self.on.leaf(kind)?;
                    if run != Some(kind) {
                        self.change(node, |node| node.flags = Node::RUN_START);
                    }
                    run = Some(kind);
                }
                Act::Write(flags) => {
                    self.write(left, flags)?;
                    run = None;
                }
                Act::Compare | Act::Range | Act::Other => {}
            }
            self.on.step()?;
            if act == Act::Range && !self.starts_value(0, mode) {
                left = Operand::new(left.first, Form::Other);
                continue;
            }
            left = self.operand(mode, usage_between(side, None, LiteralUse::Other))?;
            self.names.truncate(before);
            if left.form == Form::Absent {
                self.unexpected();
                return Ok(());
            }
        }
        Ok(())
    }

    fn next_act(&self) -> Option<Act> {
        if self.split_of() > 0 {
            // The rest of the `>>` in `a as Vec<u8>>b`.
            return Some(Act::Other);
        }
        act(self.on.operator())
    }

    /// Sets what a literal is used for, once what stands beside it is known.
    pub(super) fn settle(&mut self, operand: Operand, usage: LiteralUse) {
        let Form::Literal(row) = operand.form else {
            return;
        };
        if let Some(mark) = self.on.tree().literals.get_mut(row) {
            mark.usage = usage;
        }
    }

    /// Writes down what an assignment to `left` writes.
    fn write(&mut self, left: Operand, flags: u8) -> Done {
        if left.has_sign {
            return Ok(());
        }
        match left.form {
            Form::Name => self.assign(left.first, flags),
            Form::Field => {
                let last = self.on.last();
                let access = if flags == Node::READS {
                    Access::ReadWrite
                } else {
                    Access::Write
                };
                if let Some(mark) = self.on.tree().field_uses.last_mut()
                    && mark.field == last
                {
                    mark.access = access;
                }
                Ok(())
            }
            Form::Group => self.assign_parts(left.first),
            Form::Absent | Form::Chain | Form::Literal(_) | Form::Block | Form::Other => Ok(()),
        }
    }

    fn assign(&mut self, name: u32, flags: u8) -> Done {
        let (kind, word) = self.token(name);
        if kind == TokenKind::Name && word != words::UNDERSCORE {
            let node = self.open_at(NodeKind::Assign, name)?;
            self.change(node, |node| node.flags = flags);
        }
        Ok(())
    }

    /// `(a, b.c, [d, _]) = value` writes `a` and `d`.
    fn assign_parts(&mut self, first: u32) -> Done {
        let end = self.on.place();
        // Behind the bracket that opens the whole.
        let mut place = first + 1;
        while place < end {
            self.on.fuel().draw(1)?;
            if self.holds_no_target(place) {
                place = self.next_beside(place).unwrap_or(end);
                continue;
            }
            let is_read = matches!(
                self.operator_at(place - 1),
                Some(Operator::Dot | Operator::PathSeparator | Operator::Star)
            );
            let goes_on = matches!(
                self.operator_at(place + 1),
                Some(
                    Operator::Dot
                        | Operator::PathSeparator
                        | Operator::ParenOpen
                        | Operator::BracketOpen
                        | Operator::BraceOpen
                        | Operator::Colon
                        | Operator::Not
                )
            );
            if !is_read && !goes_on {
                self.assign(place, 0)?;
            }
            place += 1;
        }
        Ok(())
    }

    /// True for the brackets of an index, of a call whose result is used, and of a block. What
    /// stands in them is read and not written.
    fn holds_no_target(&self, place: u32) -> bool {
        let follows_name = self.token(place - 1).0 == TokenKind::Name;
        match self.operator_at(place) {
            Some(Operator::BracketOpen) if follows_name => true,
            Some(Operator::BraceOpen) => !follows_name,
            Some(Operator::BracketOpen | Operator::ParenOpen) => {
                let follows_value = matches!(
                    self.operator_at(place - 1),
                    Some(Operator::ParenClose | Operator::BracketClose | Operator::Question)
                );
                let behind = self.next_beside(place);
                follows_value
                    || matches!(
                        behind.and_then(|behind| self.operator_at(behind)),
                        Some(
                            Operator::Dot
                                | Operator::Question
                                | Operator::BracketOpen
                                | Operator::ParenOpen
                        )
                    )
            }
            _ => false,
        }
    }

    /// True when a value can start at this token.
    pub(super) fn starts_value(&self, offset: u32, mode: Mode) -> bool {
        match self.on.ahead(offset) {
            (TokenKind::Name | TokenKind::Number | TokenKind::Text | TokenKind::Lifetime, _) => {
                true
            }
            (TokenKind::Keyword, code) => !matches!(
                Keyword::from_code(code),
                Some(Keyword::Else | Keyword::As | Keyword::In | Keyword::Where)
            ),
            (TokenKind::Operator, code) => match Operator::from_code(code) {
                Some(Operator::BraceOpen) => mode != Mode::Header,
                Some(
                    Operator::ParenOpen
                    | Operator::BracketOpen
                    | Operator::BitOr
                    | Operator::Or
                    | Operator::BitAnd
                    | Operator::And
                    | Operator::Star
                    | Operator::Minus
                    | Operator::Not
                    | Operator::Less
                    | Operator::ShiftLeft
                    | Operator::PathSeparator
                    | Operator::Range
                    | Operator::RangeInclusive
                    | Operator::Hash,
                ) => true,
                _ => false,
            },
            _ => false,
        }
    }

    /// Signs, one value, and what follows it without a space: calls, fields and `?`.
    fn operand(&mut self, mode: Mode, usage: LiteralUse) -> Done<Operand> {
        let before = self.names.len();
        let start = self.on.place();
        loop {
            let since = self.on.place();
            if self.is_leaving_here() {
                self.leaving(mode)?;
                return Ok(Operand::new(since, Form::Other));
            }
            if !self.sign()? {
                break;
            }
            let last = self.token(self.on.last());
            let is_open_range = last.0 == TokenKind::Operator
                && matches!(
                    Operator::from_code(last.1),
                    Some(Operator::Range | Operator::RangeInclusive)
                );
            let can_end = is_open_range || last == (TokenKind::Name, words::YIELD);
            if can_end && !self.starts_value(0, mode) {
                return Ok(Operand::new(since, Form::Other));
            }
        }
        let first = self.on.place();
        let has_sign = first > start;
        let mut value = self.primary(mode, usage)?;
        value.has_sign = has_sign;
        if value.form == Form::Absent {
            if has_sign {
                self.unexpected();
                value.form = Form::Other;
            }
            return Ok(value);
        }
        let is_whole = mode == Mode::Statement
            && value.form == Form::Block
            && !has_sign
            && !self.on.is_operator(Operator::Dot)
            && !self.on.is_operator(Operator::Question);
        if is_whole {
            return Ok(value);
        }
        if value.form == Form::Block {
            value.form = Form::Other;
        }
        self.postfix(value, before)
    }

    fn is_leaving_here(&self) -> bool {
        matches!(
            self.on.ahead(0),
            (TokenKind::Keyword, code)
                if code == Keyword::Return.code()
                    || code == Keyword::Break.code()
                    || code == Keyword::Continue.code()
        )
    }

    /// Moves over one thing that stands before a value. False when none is here.
    fn sign(&mut self) -> Done<bool> {
        match self.on.ahead(0) {
            (TokenKind::Operator, code) => match Operator::from_code(code) {
                Some(Operator::BitAnd | Operator::And) => {
                    self.on.step()?;
                    let is_raw = self.is_word(words::RAW)
                        && matches!(self.keyword_ahead(1), Some(Keyword::Const | Keyword::Mut));
                    if is_raw {
                        self.on.step()?;
                        self.on.step()?;
                    } else {
                        self.on.eat_keyword(Keyword::Mut)?;
                    }
                }
                Some(
                    Operator::Star
                    | Operator::Minus
                    | Operator::Not
                    | Operator::Range
                    | Operator::RangeInclusive,
                ) => self.on.step()?,
                Some(Operator::Hash) => {
                    let since = self.on.place();
                    self.attributes()?;
                    return Ok(self.on.place() > since);
                }
                _ => return Ok(false),
            },
            (TokenKind::Keyword, code) if code == Keyword::Let.code() => {
                self.on.step()?;
                self.patterns()?;
                if !self.eat_equal()? {
                    self.unexpected();
                }
            }
            (TokenKind::Name, words::YIELD) if self.is_return_word() => self.on.step()?,
            (TokenKind::Name, words::BOX) if self.on.ahead(1).0 == TokenKind::Name => {
                self.on.step()?;
            }
            _ => return Ok(false),
        }
        Ok(true)
    }
}
