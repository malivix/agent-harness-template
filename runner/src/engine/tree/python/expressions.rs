//! Expressions outside of brackets: `lambda`, `a if b else c`, and operands between operators.
//!
//! The strength of operators is not read. No node depends on it: `and` and `or` leave a node
//! where they stand.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ClosureMark, Keyword, LiteralUse, Node, NodeKind, Operator, TokenKind, TokenSpan,
};
use super::super::Moment;
use super::super::usage::{Side, usage_between};
use super::operators::{BINARY, COMPARING, GOING_ON, STARTING, has};
use super::target::Target;
use super::value::Value;
use super::{Python, row};

impl Python<'_> {
    /// True when an expression can begin here. Without one, a comma was the last.
    pub(super) fn is_at_expression(&self) -> bool {
        match self.reader.ahead(0) {
            (
                TokenKind::Name | TokenKind::Number | TokenKind::Text | TokenKind::TemplateStart,
                _,
            ) => true,
            (TokenKind::Operator, code) => has(STARTING, code),
            (TokenKind::Keyword, _) => matches!(
                self.reader.keyword(),
                Some(
                    Keyword::PyNone
                        | Keyword::PyTrue
                        | Keyword::PyFalse
                        | Keyword::Not
                        | Keyword::Lambda
                        | Keyword::Await
                )
            ),
            _ => false,
        }
    }

    /// `yield`, or expressions with commas between them.
    pub(super) fn values(&mut self) -> Result<Value, Reason> {
        if self.reader.eat_keyword(Keyword::Yield)? {
            if self.reader.eat_keyword(Keyword::From)? {
                self.expression()?;
            } else if self.is_at_expression() {
                self.list()?;
            }
            return Ok(Value::OTHER);
        }
        self.list()
    }

    /// Expressions with commas between them. A single one keeps its value.
    pub(super) fn list(&mut self) -> Result<Value, Reason> {
        let is_starred = self.eat(Operator::Star)?;
        let first = self.expression()?;
        let mut is_single = !is_starred;
        while self.eat(Operator::Comma)? {
            is_single = false;
            if !self.is_at_expression() {
                break;
            }
            self.eat(Operator::Star)?;
            self.expression()?;
        }
        Ok(if is_single { first } else { Value::OTHER })
    }

    /// One expression. Everything that nests goes through here and takes a level.
    pub(super) fn expression(&mut self) -> Result<Value, Reason> {
        self.reader.enter()?;
        let value = if self.reader.is_keyword(Keyword::Lambda) {
            self.closure()?
        } else {
            let start = self.reader.moment();
            let value = self.operands()?;
            if self.reader.is_keyword(Keyword::If) {
                self.ternaries(start)?;
                Value::OTHER
            } else {
                value
            }
        };
        self.reader.leave();
        Ok(value)
    }

    /// `a if b else c if d else e`, from the first `if` on. `start` is the moment before `a`.
    fn ternaries(&mut self, mut start: Moment) -> Result<(), Reason> {
        let mut open = Vec::new();
        while self.reader.is_keyword(Keyword::If) {
            let kinds = [NodeKind::Ternary, NodeKind::Condition];
            let [ternary, chosen] = self.reader.wrap_in(start, kinds)?;
            self.reader.close(chosen);
            self.reader.step()?;
            let tested = self.below(NodeKind::Condition, |own| own.operands().map(drop))?;
            self.set_flag(tested, Node::TESTED);
            if !self.reader.eat_keyword(Keyword::Else)? {
                self.unknown();
                self.reader.close(ternary);
                break;
            }
            open.push((ternary, self.reader.open(NodeKind::Condition)?));
            if self.reader.is_keyword(Keyword::Lambda) {
                self.expression()?;
                break;
            }
            start = self.reader.moment();
            self.operands()?;
        }
        for (ternary, last) in open.into_iter().rev() {
            self.reader.close(last);
            self.reader.close(ternary);
        }
        Ok(())
    }

    /// Operands with operators between them, without `if` and `lambda`.
    pub(super) fn operands(&mut self) -> Result<Value, Reason> {
        let mut value = self.operand()?;
        let mut before = None;
        // The keyword of the last `and` or `or`. Equal ones in a row are one run.
        let mut run = None;
        loop {
            let (kind, code) = self.reader.ahead(0);
            let side = match self.reader.keyword() {
                Some(word @ (Keyword::And | Keyword::Or)) => {
                    self.short_circuit(word, run)?;
                    run = Some(word);
                    Side::Parts
                }
                Some(Keyword::In | Keyword::Is) => Side::Compares,
                Some(Keyword::Not) if self.is_not_in() => {
                    self.reader.step()?;
                    Side::Compares
                }
                None if kind == TokenKind::Operator && has(COMPARING, code) => Side::Compares,
                None if kind == TokenKind::Operator && has(BINARY, code) => Side::Joins,
                _ => {
                    if before.is_some() {
                        self.set_usage(value, self.usage_between(before, None));
                        value = Value::OTHER;
                    }
                    return Ok(value);
                }
            };
            self.set_usage(value, self.usage_between(before, Some(side)));
            self.reader.step()?;
            if side == Side::Compares {
                // `is not` is one operator.
                self.reader.eat_keyword(Keyword::Not)?;
            }
            before = Some(side);
            // Several texts beside each other are one value, and all of them have its use.
            let usage = match side {
                Side::Parts => self.context.usage,
                Side::Compares | Side::Joins => self.usage_between(before, None),
            };
            value = self.using(usage, Self::operand)?;
        }
    }

    /// In an assertion the compared value is the expected one.
    fn usage_between(&self, before: Option<Side>, after: Option<Side>) -> LiteralUse {
        let own = self.context.usage;
        let usage = usage_between(before, after, own);
        if usage == LiteralUse::Compared && own == LiteralUse::Expected {
            return own;
        }
        usage
    }

    fn is_not_in(&self) -> bool {
        self.reader.ahead(1) == (TokenKind::Keyword, Keyword::In.code())
    }

    fn short_circuit(&mut self, word: Keyword, run: Option<Keyword>) -> Result<(), Reason> {
        let kind = if word == Keyword::And {
            NodeKind::And
        } else {
            NodeKind::Or
        };
        let node = self.reader.leaf(kind)?;
        if run != Some(word) {
            self.set_flag(node, Node::RUN_START);
        }
        Ok(())
    }

    /// One operand with the signs before it, or `name := value`.
    fn operand(&mut self) -> Result<Value, Reason> {
        let first = self.reader.place();
        let mut is_awaited = false;
        loop {
            let is_sign = match self.reader.ahead(0) {
                (TokenKind::Name, _) if self.is_next(Operator::Define) => {
                    self.write_name(Target::Bind)?;
                    self.reader.step()?;
                    self.expression()?;
                    return Ok(Value::OTHER);
                }
                (TokenKind::Operator, _) => {
                    self.is(Operator::Minus) || self.is(Operator::Plus) || self.is(Operator::Tilde)
                }
                (TokenKind::Keyword, _) if self.reader.is_keyword(Keyword::Await) => {
                    self.reader.leaf(NodeKind::Await)?;
                    is_awaited = true;
                    true
                }
                (TokenKind::Keyword, _) => self.reader.is_keyword(Keyword::Not),
                _ => false,
            };
            if !is_sign {
                break;
            }
            self.reader.step()?;
        }
        let has_sign = self.reader.place() > first;
        let value = self.chain(None)?;
        if is_awaited && let Some(call) = value.call {
            let calls = &mut self.reader.tree().calls;
            if let Some(call) = calls.get_mut(call as usize) {
                call.is_awaited = true;
            }
        }
        Ok(if has_sign {
            // `-1` is still one number.
            Value {
                literal: value.literal,
                ..Value::OTHER
            }
        } else {
            value
        })
    }

    /// An atom with all that follows it: `.name`, `(...)` and `[...]`. With a target, the last
    /// part is written and not read.
    pub(super) fn chain(&mut self, target: Option<Target>) -> Result<Value, Reason> {
        let first = self.reader.place();
        let Some(mut value) = self.atom()? else {
            self.unknown();
            return Ok(Value::OTHER);
        };
        while let (TokenKind::Operator, code) = self.reader.ahead(0) {
            if !has(GOING_ON, code) {
                break;
            }
            if code == Operator::Dot.code() {
                self.reader.step()?;
                if self.reader.kind() != TokenKind::Name {
                    self.unknown();
                    break;
                }
                self.field(first, &mut value, target)?;
            } else if self.reader.mate().is_none() {
                // The line or the bracket around it makes the gap.
                break;
            } else if code == Operator::ParenOpen.code() {
                self.call(&mut value)?;
            } else {
                self.element()?;
                value = Value::OTHER;
            }
        }
        Ok(value)
    }

    /// `None` when nothing here can be a value. Then nothing moved.
    fn atom(&mut self) -> Result<Option<Value>, Reason> {
        let first = self.reader.place();
        match self.reader.ahead(0) {
            (TokenKind::Name, _) => {
                self.reader.step()?;
                return Ok(Some(Value {
                    names: Some(first),
                    ..Value::default()
                }));
            }
            (TokenKind::Number | TokenKind::Text | TokenKind::TemplateStart, _) => {
                return self.texts().map(Some);
            }
            (TokenKind::Keyword, _) => {
                if matches!(
                    self.reader.keyword(),
                    Some(Keyword::PyNone | Keyword::PyTrue | Keyword::PyFalse)
                ) {
                    self.reader.step()?;
                    return Ok(Some(Value::OTHER));
                }
            }
            (TokenKind::Operator, _) => {
                if self.eat(Operator::Ellipsis)? {
                    return Ok(Some(Value::OTHER));
                }
                if let Some(end) = self.reader.mate() {
                    return self.group(end).map(Some);
                }
            }
            _ => {}
        }
        Ok(None)
    }

    /// `lambda a, b=1: a + b`.
    fn closure(&mut self) -> Result<Value, Reason> {
        let first = self.reader.place();
        let node = self.reader.open(NodeKind::Closure)?;
        let function = self.context.function;
        let closures = &mut self.reader.tree().closures;
        closures.push(ClosureMark {
            node,
            span: TokenSpan { first, last: first },
            function,
        });
        let own = row(closures.len()) - 1;
        self.reader.step()?;
        let scope = self.names.enter();
        let mut count = 0;
        self.using(LiteralUse::Other, |python| {
            python.below(NodeKind::Condition, |body| {
                let names = body.reader.open(NodeKind::Statement)?;
                count = body.closure_parameters()?;
                body.reader.close_or_drop(names);
                if !body.eat(Operator::Colon)? {
                    body.unknown();
                }
                body.expression().map(drop)
            })
        })?;
        self.names.leave(&scope);
        self.reader.close(node);
        self.set_count(node, count);
        let last = self.reader.last();
        if let Some(closure) = self.reader.tree().closures.get_mut(own as usize) {
            closure.span.last = last;
        }
        Ok(Value::OTHER)
    }

    /// The parameters of a `lambda`. They have no rows, so each leaves a node where it is made.
    fn closure_parameters(&mut self) -> Result<u32, Reason> {
        let mut count = 0;
        while !self.is(Operator::Colon) {
            let is_mark = self.eat(Operator::Slash)?
                || self.eat(Operator::Star)?
                || self.eat(Operator::Power)?;
            if self.reader.kind() == TokenKind::Name {
                count += 1;
                self.write_name(Target::Bind)?;
                if self.eat(Operator::Equal)? {
                    self.expression()?;
                }
            } else if !is_mark {
                break;
            }
            if !self.eat(Operator::Comma)? {
                break;
            }
        }
        Ok(count)
    }
}
