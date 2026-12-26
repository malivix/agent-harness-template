//! Brackets that hold values: tuples, lists, sets, dictionaries, elements and comprehensions.

use super::super::super::answer::Reason;
use super::super::super::facts::{Keyword, LiteralUse, NodeKind, Operator, TokenKind};
use super::Python;
use super::target::Target;
use super::value::Value;

impl Python<'_> {
    /// `(...)`, `[...]` or `{...}`. `end` is the closing bracket. One value in round brackets
    /// stays what it is.
    pub(super) fn group(&mut self, end: u32) -> Result<Value, Reason> {
        let is_round = self.is(Operator::ParenOpen);
        let is_brace = self.is(Operator::BraceOpen);
        self.reader.step()?;
        let value = if is_round {
            self.parts(end)?
        } else {
            self.using(LiteralUse::Built, |own| {
                if is_brace {
                    own.entries(end)
                } else {
                    own.parts(end).map(drop)
                }
            })?;
            Value::OTHER
        };
        self.leave_group(end)?;
        Ok(value)
    }

    /// The parts of a tuple or list. The value is that of the only part.
    fn parts(&mut self, end: u32) -> Result<Value, Reason> {
        if self.reader.is_keyword(Keyword::Yield) {
            return self.values();
        }
        if self.reader.place() == end {
            return Ok(Value::OTHER);
        }
        let first = self.part()?;
        if !self.is(Operator::Comma) {
            return Ok(first);
        }
        self.set_usage(first, LiteralUse::Built);
        self.using(LiteralUse::Built, |own| {
            while own.eat(Operator::Comma)? && own.reader.place() < end {
                own.part()?;
            }
            Ok(Value::OTHER)
        })
    }

    fn part(&mut self) -> Result<Value, Reason> {
        let calls = self.reader.tree().calls.len();
        let is_starred = self.eat(Operator::Star)?;
        let value = self.expression()?;
        let has_clauses = self.clauses(calls)?;
        Ok(if is_starred || has_clauses {
            Value::OTHER
        } else {
            value
        })
    }

    /// The parts of a set or dictionary.
    fn entries(&mut self, end: u32) -> Result<(), Reason> {
        let mut has_keys = None;
        while self.reader.place() < end {
            let calls = self.reader.tree().calls.len();
            let mut has_key = true;
            if self.eat(Operator::Power)? {
                self.expression()?;
            } else {
                let is_starred = self.eat(Operator::Star)?;
                let key = self.expression()?;
                has_key = !is_starred && self.eat(Operator::Colon)?;
                if has_key {
                    self.set_usage(key, LiteralUse::Key);
                    self.expression()?;
                }
            }
            // All parts have a key, or none has.
            if *has_keys.get_or_insert(has_key) != has_key {
                self.unknown();
            }
            self.clauses(calls)?;
            if !self.eat(Operator::Comma)? {
                break;
            }
        }
        Ok(())
    }

    /// The `for` and `if` of a comprehension. `calls` is the number of calls before the value
    /// that stands in front of them; that value is computed in each round. False without one.
    pub(super) fn clauses(&mut self, calls: usize) -> Result<bool, Reason> {
        if !self.reader.is_keyword(Keyword::For) && !self.reader.is_keyword(Keyword::Async) {
            return Ok(false);
        }
        let outer = self.context.loops;
        let value_calls = calls..self.reader.tree().calls.len();
        loop {
            if self.is_async_for() {
                self.reader.step()?;
            }
            if self.reader.is_keyword(Keyword::For) {
                self.reader.leaf(NodeKind::ListLoop)?;
                self.reader.step()?;
                self.targets(Target::Inner)?;
                if !self.reader.eat_keyword(Keyword::In)? {
                    self.unknown();
                }
                self.using(LiteralUse::Other, Self::operands)?;
                self.context.loops = self.context.loops.saturating_add(1);
            } else if self.reader.is_keyword(Keyword::If) {
                self.reader.leaf(NodeKind::ListFilter)?;
                self.reader.step()?;
                self.using(LiteralUse::Other, Self::operands)?;
            } else {
                break;
            }
        }
        let loops = self.context.loops - outer;
        self.context.loops = outer;
        self.reader.fuel().draw(value_calls.len() as u64)?;
        for call in &mut self.reader.tree().calls[value_calls] {
            call.loop_depth = call.loop_depth.saturating_add(loops);
        }
        Ok(true)
    }

    fn is_async_for(&self) -> bool {
        self.reader.is_keyword(Keyword::Async)
            && self.reader.ahead(1) == (TokenKind::Keyword, Keyword::For.code())
    }

    /// `[index]` or `[from:to:step]` behind a value. Its partner is known.
    pub(super) fn element(&mut self) -> Result<(), Reason> {
        let Some(end) = self.reader.mate() else {
            return Ok(());
        };
        self.reader.step()?;
        if self.reader.place() == end {
            self.unknown();
        }
        self.using(LiteralUse::Key, |own| {
            while own.reader.place() < end {
                own.slice()?;
                if !own.eat(Operator::Comma)? {
                    break;
                }
            }
            Ok(())
        })?;
        self.leave_group(end)
    }

    /// `index` or `from:to:step`, where each part can be left out.
    fn slice(&mut self) -> Result<(), Reason> {
        self.eat(Operator::Star)?;
        loop {
            if self.is_at_expression() {
                self.expression()?;
            }
            if !self.eat(Operator::Colon)? {
                return Ok(());
            }
        }
    }
}
