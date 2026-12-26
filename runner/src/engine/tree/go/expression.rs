//! Expressions: values with operators between them, and what follows a value.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    Access, FieldMark, Keyword, LiteralUse, Node, NodeKind, Operator, TokenSpan,
};
use super::{Go, length};

/// What an expression turned out to be, as far as the code around it asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// One name, at this token.
    Name(u32),
    /// `a.b`, with its row in `Tree::field_uses`.
    Field(u32),
    /// `a[i]` or `a[T]`. When `a` is a [`Form::Field`], its row.
    Element(Option<u32>),
    /// `a[T, U]`, which can only be a list of types. As above.
    Instance(Option<u32>),
    /// A number or a text, also with a sign before it: its row in `Tree::literals`.
    Literal(u32),
    /// A type that can only be one, such as `[]T`. A `{` behind it opens its elements everywhere.
    Type,
    /// Anything else.
    Other,
}

/// An expression that was read.
#[derive(Clone, Copy, Debug)]
pub(super) struct Value {
    pub(super) form: Form,
    /// A part of it is no name. The other parts are on top of `Go::names`.
    pub(super) is_partial: bool,
}

impl Value {
    pub(super) const OTHER: Self = Self::new(Form::Other);

    /// A value without names.
    pub(super) const fn new(form: Form) -> Self {
        Self {
            form,
            is_partial: true,
        }
    }
}

impl Go<'_> {
    /// Moves over one expression. `usage` is for a literal that is all of it. A gap when there is
    /// none.
    pub(super) fn expression(&mut self, usage: LiteralUse) -> Result<Value, Reason> {
        let base = self.names.len();
        let value = self.expression_with_names(usage)?;
        self.names.truncate(base);
        Ok(value)
    }

    /// As [`Go::expression`], and leaves the names of the value in `Go::names`.
    ///
    /// Operators of all ranks are one loop: no node depends on the rank.
    pub(super) fn expression_with_names(&mut self, usage: LiteralUse) -> Result<Value, Reason> {
        self.reader.enter()?;
        let base = self.names.len();
        let (mut before, mut run) = (None, None);
        let value = loop {
            let is_changed = self.signs()?;
            let value = self.value()?;
            let after = self.reader.operator().filter(|&here| is_binary(here));
            if let Form::Literal(row) = value.form {
                self.use_literal(row, usage_between(before, after, usage));
            }
            let Some(operator) = after else {
                let is_literal = matches!(value.form, Form::Literal(_));
                if before.is_none() && (!is_changed || is_literal) {
                    break value;
                }
                self.names.truncate(base);
                break Value::OTHER;
            };
            self.names.truncate(base);
            if let Some(kind) = short_circuit(operator) {
                let node = self.reader.leaf(kind)?;
                if run != Some(kind) {
                    self.set_flags(node, Node::RUN_START);
                }
                run = Some(kind);
            }
            self.reader.step()?;
            before = Some(operator);
        };
        self.reader.leave();
        Ok(value)
    }

    /// Moves over the operators before a value. True when there was one.
    fn signs(&mut self) -> Result<bool, Reason> {
        let first = self.reader.place();
        while self.reader.operator().is_some_and(is_sign) {
            self.reader.step()?;
        }
        Ok(self.reader.place() > first)
    }

    /// A value with all that follows it: `a.b(c)[d].(T){e}`.
    fn value(&mut self) -> Result<Value, Reason> {
        let (base, first) = (self.names.len(), self.reader.place());
        let mut value = self.operand()?;
        loop {
            value = match self.reader.operator() {
                Some(Operator::Dot) => self.selected(value, base, first)?,
                Some(Operator::ParenOpen) => self.call(value, base)?,
                Some(Operator::BracketOpen) => self.element(value, base)?,
                Some(Operator::BraceOpen) if self.takes_elements(value) => {
                    if let Form::Field(row) | Form::Element(Some(row)) | Form::Instance(Some(row)) =
                        value.form
                    {
                        // It was the name of a type.
                        self.drop_fields(row);
                    }
                    self.names.truncate(base);
                    self.elements()?;
                    Value::OTHER
                }
                _ => return Ok(value),
            };
        }
    }

    fn takes_elements(&self, value: Value) -> bool {
        match value.form {
            Form::Type => true,
            Form::Name(_) | Form::Field(_) | Form::Element(_) | Form::Instance(_) => {
                !self.is_header
            }
            Form::Literal(_) | Form::Other => false,
        }
    }

    /// `.name`, `.(T)` or `.(type)`. The value starts at `first`.
    fn selected(&mut self, value: Value, base: usize, first: u32) -> Result<Value, Reason> {
        let before = self.reader.last();
        self.reader.step()?;
        if self.reader.is_operator(Operator::ParenOpen) {
            self.names.truncate(base);
            if let Some(end) = self.open_group()? {
                if self.reader.eat_keyword(Keyword::Type)? {
                    self.is_type_switch = true;
                } else {
                    self.any_type()?;
                }
                self.close_group(end)?;
            }
            return Ok(Value::OTHER);
        }
        let Some(field) = self.expect_name()? else {
            return Ok(Value::OTHER);
        };
        self.names.push(field);
        let function = self.scope.function;
        let uses = &mut self.reader.tree().field_uses;
        uses.push(FieldMark {
            function,
            receiver: TokenSpan {
                first,
                last: before.max(first),
            },
            field,
            access: Access::Read,
        });
        Ok(Value {
            form: Form::Field(length(uses) - 1),
            is_partial: value.is_partial,
        })
    }

    /// `[i]`, `[a:b]`, `[T]` or `[T, U]`.
    fn element(&mut self, value: Value, base: usize) -> Result<Value, Reason> {
        let row = if let Form::Field(row) = value.form {
            Some(row)
        } else {
            None
        };
        let inner = self.names.len();
        let mut is_list = false;
        if let Some(end) = self.open_group()? {
            let is_header = std::mem::take(&mut self.is_header);
            if self.reader.place() == end {
                self.missing();
            }
            while self.reader.place() < end {
                if !self.reader.is_operator(Operator::Colon) {
                    self.expression(LiteralUse::Key)?;
                }
                if self.reader.eat_operator(Operator::Comma)? {
                    is_list |= self.reader.place() < end;
                } else if !self.reader.eat_operator(Operator::Colon)? {
                    break;
                }
            }
            self.is_header = is_header;
            self.close_group(end)?;
        }
        if is_list {
            self.names.truncate(inner);
            return Ok(Value {
                form: Form::Instance(row),
                is_partial: value.is_partial,
            });
        }
        self.names.truncate(base);
        Ok(Value::new(Form::Element(row)))
    }

    /// Takes off the uses of fields from `row` on.
    pub(super) fn drop_fields(&mut self, row: u32) {
        self.reader.tree().field_uses.truncate(row as usize);
    }

    pub(super) fn use_literal(&mut self, row: u32, usage: LiteralUse) {
        if let Some(own) = self.reader.tree().literals.get_mut(row as usize) {
            own.usage = usage;
        }
    }
}

fn is_sign(operator: Operator) -> bool {
    matches!(
        operator,
        Operator::Plus
            | Operator::Minus
            | Operator::Not
            | Operator::Caret
            | Operator::Star
            | Operator::BitAnd
            | Operator::Channel
    )
}

fn is_binary(operator: Operator) -> bool {
    short_circuit(operator).is_some()
        || is_comparison(operator)
        || matches!(
            operator,
            Operator::Plus
                | Operator::Minus
                | Operator::BitOr
                | Operator::Caret
                | Operator::Star
                | Operator::Slash
                | Operator::Percent
                | Operator::ShiftLeft
                | Operator::ShiftRight
                | Operator::BitAnd
                | Operator::AndNot
        )
}

fn is_comparison(operator: Operator) -> bool {
    matches!(
        operator,
        Operator::Same
            | Operator::Different
            | Operator::Less
            | Operator::LessOrEqual
            | Operator::Greater
            | Operator::GreaterOrEqual
    )
}

fn short_circuit(operator: Operator) -> Option<NodeKind> {
    if operator == Operator::And {
        Some(NodeKind::And)
    } else if operator == Operator::Or {
        Some(NodeKind::Or)
    } else {
        None
    }
}

/// The use of a literal between two operators. `alone` holds when there is none.
fn usage_between(
    before: Option<Operator>,
    after: Option<Operator>,
    alone: LiteralUse,
) -> LiteralUse {
    let sides = [before, after];
    let mut found = sides.iter().flatten().copied();
    // `a == 1 + b` compares the sum, and `a == 1 && b` the number.
    let is_whole = found
        .clone()
        .all(|side| is_comparison(side) || short_circuit(side).is_some());
    if before.is_none() && after.is_none() {
        alone
    } else if is_whole && found.any(is_comparison) {
        LiteralUse::Compared
    } else {
        LiteralUse::Other
    }
}
