//! Calls and fields.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    Access, ArgumentMark, CallMark, FieldMark, LiteralUse, MemberKind, MemberMark, NodeKind,
    Operator, Rows, TokenKind, TokenSpan,
};
use super::operators::{GOING_ON, has};
use super::target::Target;
use super::value::Value;
use super::{Python, row};

impl Python<'_> {
    /// The name behind a dot. `first` begins the value before the dot.
    pub(super) fn field(
        &mut self,
        first: u32,
        value: &mut Value,
        target: Option<Target>,
    ) -> Result<(), Reason> {
        let field = self.reader.place();
        value.names = value.names.or(Some(field));
        value.call = None;
        value.literal = None;
        let next = match self.reader.ahead(1) {
            (TokenKind::Operator, code) if has(GOING_ON, code) => Some(code),
            _ => None,
        };
        // A method that is called is no use of a field.
        if next != Some(Operator::ParenOpen.code()) {
            let access = match target {
                Some(Target::Update) if next.is_none() => Access::ReadWrite,
                Some(_) if next.is_none() => Access::Write,
                _ => Access::Read,
            };
            let receiver = TokenSpan {
                first,
                last: field - 2,
            };
            let function = self.context.function;
            self.reader.tree().field_uses.push(FieldMark {
                function,
                receiver,
                field,
                access,
            });
            if access == Access::Write && target != Some(Target::Delete) {
                self.own_field(receiver);
            }
        }
        self.reader.step()
    }

    /// A field of `self` that a method writes is a member of its class.
    fn own_field(&mut self, receiver: TokenSpan) {
        let (_, field) = self.reader.ahead(0);
        let values = &self.reader.tokens().value;
        let object = values.get(receiver.first as usize).copied();
        if receiver.first == receiver.last
            && self.context.receiver.is_some()
            && self.context.receiver == object
            && self.fields.make(field)
        {
            self.members.push(MemberMark {
                name: self.reader.place(),
                written: None,
                kind: MemberKind::Field,
            });
        }
    }

    /// The arguments of a call. The reader stands at the bracket, whose partner is known.
    pub(super) fn call(&mut self, value: &mut Value) -> Result<(), Reason> {
        let Some(end) = self.reader.mate() else {
            return Ok(());
        };
        let callee = self.callee(value)?;
        let segments = &self.reader.tree().segments;
        let name = Rows::of(callee, segments).last().copied();
        let node = self.reader.open(NodeKind::Call)?;
        let name = name.unwrap_or(self.reader.last());
        if let Some(node) = self.reader.node(node) {
            node.token = name;
        }
        let mark = CallMark {
            node,
            function: self.context.function,
            callee,
            is_partial: value.is_partial,
            arguments: Rows::default(),
            loop_depth: self.context.loops,
            is_awaited: false,
        };
        let calls = &mut self.reader.tree().calls;
        calls.push(mark);
        let own = row(calls.len()) - 1;
        let usage = if self.reader.text(name).starts_with(b"assert") {
            LiteralUse::Expected
        } else {
            LiteralUse::Passed
        };
        self.reader.step()?;
        let before = self.arguments.len();
        self.using(usage, |python| python.call_arguments(end))?;
        self.leave_group(end)?;
        self.reader.close(node);
        let tree = self.reader.tree();
        let start = row(tree.arguments.len());
        tree.arguments.extend(self.arguments.drain(before..));
        let arguments = Rows {
            start,
            end: row(tree.arguments.len()),
        };
        if let Some(call) = tree.calls.get_mut(own as usize) {
            call.arguments = arguments;
        }
        self.set_count(node, arguments.len());
        *value = Value {
            call: Some(own),
            ..Value::OTHER
        };
        Ok(())
    }

    /// Writes the names of what is called, which end before the next token.
    fn callee(&mut self, value: &Value) -> Result<Rows, Reason> {
        let start = row(self.reader.tree().segments.len());
        let end = self.reader.place();
        let names = value.names.unwrap_or(end)..end;
        self.reader.fuel().draw(names.len() as u64)?;
        let kinds = &self.reader.tokens().kind;
        for token in names {
            if kinds.get(token as usize) == Some(&TokenKind::Name) {
                self.reader.tree().segments.push(token);
            }
        }
        Ok(Rows {
            start,
            end: row(self.reader.tree().segments.len()),
        })
    }

    /// The arguments of a call or of a class up to `end`.
    pub(super) fn call_arguments(&mut self, end: u32) -> Result<(), Reason> {
        while self.reader.place() < end {
            let calls = self.reader.tree().calls.len();
            let mut name = None;
            if self.reader.kind() == TokenKind::Name && self.is_next(Operator::Equal) {
                name = Some(self.reader.place());
                self.reader.step()?;
                self.reader.step()?;
            }
            let first = self.reader.place();
            if name.is_none() && !self.eat(Operator::Star)? {
                self.eat(Operator::Power)?;
            }
            self.expression()?;
            self.clauses(calls)?;
            let last = self.reader.last().max(first);
            self.arguments.push(ArgumentMark {
                name,
                value: TokenSpan { first, last },
            });
            if !self.eat(Operator::Comma)? {
                break;
            }
        }
        Ok(())
    }
}
