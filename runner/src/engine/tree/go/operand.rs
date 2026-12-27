//! What an expression starts with, and what its brackets hold.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ArgumentMark, CallMark, Keyword, LiteralMark, LiteralUse, NodeIndex, NodeKind, Operator, Rows,
    TokenKind, TokenSpan,
};
use super::expression::{Form, Value};
use super::{Go, length, words};

/// The expected value of an assertion is one of its first arguments: `Equal(t, 5, x)`, or
/// `Equal(5, x)` on a value that holds `t`. Behind them stands the message.
const COMPARED_ARGUMENTS: usize = 3;

impl Go<'_> {
    pub(super) fn operand(&mut self) -> Result<Value, Reason> {
        let kind = self.reader.kind();
        if kind == TokenKind::Name {
            let name = self.reader.place();
            self.names.push(name);
            self.reader.step()?;
            return Ok(Value {
                form: Form::Name(name),
                is_partial: false,
            });
        }
        if matches!(kind, TokenKind::Number | TokenKind::Text) {
            return Ok(Value::new(Form::Literal(self.literal()?)));
        }
        if self.reader.is_operator(Operator::ParenOpen) {
            return self.in_brackets();
        }
        if self.reader.is_operator(Operator::BracketOpen) {
            self.any_type()?;
            return Ok(Value::new(Form::Type));
        }
        self.keyword_operand()
    }

    fn keyword_operand(&mut self) -> Result<Value, Reason> {
        match self.reader.keyword() {
            Some(Keyword::Func) => {
                self.closure_or_type()?;
                Ok(Value::OTHER)
            }
            Some(Keyword::Struct | Keyword::Map) => {
                self.any_type()?;
                Ok(Value::new(Form::Type))
            }
            Some(Keyword::Interface | Keyword::Chan) => {
                self.any_type()?;
                Ok(Value::OTHER)
            }
            _ => {
                self.missing();
                Ok(Value::OTHER)
            }
        }
    }

    /// `(a.b)` has the names of what is inside.
    fn in_brackets(&mut self) -> Result<Value, Reason> {
        let Some(end) = self.open_group()? else {
            return Ok(Value::OTHER);
        };
        let is_header = std::mem::take(&mut self.is_header);
        let value = self.expression_with_names(LiteralUse::Other)?;
        self.is_header = is_header;
        self.close_group(end)?;
        Ok(value)
    }

    /// Moves over a number or a text. The result is its row.
    pub(super) fn literal(&mut self) -> Result<u32, Reason> {
        let token = self.reader.place();
        self.reader.step()?;
        let function = self.scope.function;
        let literals = &mut self.reader.tree().literals;
        literals.push(LiteralMark {
            token,
            function,
            usage: LiteralUse::Other,
        });
        Ok(length(literals) - 1)
    }

    /// `(a, b...)` behind a value, whose names stand from `base` on.
    pub(super) fn call(&mut self, value: Value, base: usize) -> Result<Value, Reason> {
        if let Form::Field(row) | Form::Instance(Some(row)) = value.form {
            // A method that is called is no field.
            self.drop_fields(row);
        }
        let callee = self.names.get(base..).unwrap_or_default();
        let token = callee.last().copied().unwrap_or(self.reader.last());
        let usage = self.argument_use(value, base);
        let node = self.reader.open(NodeKind::Call)?;
        self.change(node, token, 0);
        let row = self.call_mark(node, value, base);
        self.names.truncate(base);
        let first = self.arguments.len();
        if let Some(end) = self.open_group()? {
            let is_header = std::mem::take(&mut self.is_header);
            self.read_arguments(end, usage)?;
            self.is_header = is_header;
            self.close_group(end)?;
        }
        self.finish_call(row, first);
        self.reader.close(node);
        Ok(Value::OTHER)
    }

    fn call_mark(&mut self, node: NodeIndex, value: Value, base: usize) -> usize {
        let scope = self.scope;
        let tree = self.reader.tree();
        let start = length(&tree.segments);
        tree.segments
            .extend_from_slice(self.names.get(base..).unwrap_or_default());
        let end = length(&tree.segments);
        tree.calls.push(CallMark {
            node,
            function: scope.function,
            callee: Rows { start, end },
            is_partial: value.is_partial,
            arguments: Rows::default(),
            loop_depth: scope.loops,
            is_awaited: false,
        });
        tree.calls.len() - 1
    }

    fn read_arguments(&mut self, end: u32, usage: LiteralUse) -> Result<(), Reason> {
        let first_argument = self.arguments.len();
        while self.reader.place() < end {
            let first = self.reader.place();
            let position = self.arguments.len() - first_argument;
            self.expression(if position < COMPARED_ARGUMENTS {
                usage
            } else {
                LiteralUse::Passed
            })?;
            let last = self.reader.last();
            if last >= first {
                self.arguments.push(ArgumentMark {
                    name: None,
                    value: TokenSpan { first, last },
                });
            }
            self.reader.eat_operator(Operator::Ellipsis)?;
            if !self.reader.eat_operator(Operator::Comma)? {
                break;
            }
        }
        Ok(())
    }

    /// Moves the arguments from `first` on into the tree. They stand together there, so those of a
    /// call inside of an argument come before them.
    fn finish_call(&mut self, row: usize, first: usize) {
        let count = self.arguments.len() - first;
        let tree = self.reader.tree();
        let start = length(&tree.arguments);
        tree.arguments.extend(self.arguments.drain(first..));
        let end = length(&tree.arguments);
        if let Some(call) = tree.calls.get_mut(row) {
            call.arguments = Rows { start, end };
            let node = call.node;
            self.set_count(node, u32::try_from(count).unwrap_or(u32::MAX));
        }
    }

    /// What a literal is that is one of the first arguments.
    fn argument_use(&self, value: Value, base: usize) -> LiteralUse {
        let number = |token: u32| {
            let values = &self.reader.tokens().value;
            values.get(token as usize).copied().unwrap_or(words::BLANK)
        };
        match self.names.get(base..) {
            Some(&[package, function])
                if !value.is_partial
                    && words::ASSERTIONS.contains(&number(package))
                    && words::COMPARING.contains(&number(function)) =>
            {
                LiteralUse::Expected
            }
            _ => LiteralUse::Passed,
        }
    }

    /// `{a, b: c, {d}}` behind a type.
    pub(super) fn elements(&mut self) -> Result<(), Reason> {
        self.reader.enter()?;
        if let Some(end) = self.open_group()? {
            let is_header = std::mem::take(&mut self.is_header);
            self.list_elements(end)?;
            self.is_header = is_header;
            self.close_group(end)?;
        }
        self.reader.leave();
        Ok(())
    }

    fn list_elements(&mut self, end: u32) -> Result<(), Reason> {
        while self.reader.place() < end {
            let form = self.element_part()?;
            if self.reader.eat_operator(Operator::Colon)? {
                if let Form::Literal(row) = form {
                    self.use_literal(row, LiteralUse::Key);
                }
                self.element_part()?;
            }
            if !self.reader.eat_operator(Operator::Comma)? {
                break;
            }
        }
        Ok(())
    }

    fn element_part(&mut self) -> Result<Form, Reason> {
        if self.reader.is_operator(Operator::BraceOpen) {
            self.elements()?;
            return Ok(Form::Other);
        }
        Ok(self.expression(LiteralUse::Built)?.form)
    }
}
