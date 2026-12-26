//! What follows a value: calls, fields, indexes, `?`, `.await` and `as`.

use super::super::super::facts::{
    Access, ArgumentMark, CallMark, FieldMark, Keyword, LiteralUse, Node, NodeKind, Operator, Rows,
    TokenKind, TokenSpan,
};
use super::expressions::Mode;
use super::operand::{Form, Operand};
use super::types::Bounds;
use super::{Done, Reader, rows};

/// What was read behind a value.
enum Follower {
    Nothing,
    /// A field: the chain goes on.
    Field,
    /// A call, by its row in `Tree::calls`.
    Call(usize),
    Other,
}

impl Reader<'_> {
    /// Reads all that follows `value`. The names of its chain stand in `names` from `before` on.
    pub(super) fn postfix(&mut self, value: Operand, before: usize) -> Done<Operand> {
        let mut value = value;
        // The last call, while nothing followed it.
        let mut call = None;
        loop {
            let follower = self.follower(value, before, call)?;
            call = None;
            match follower {
                Follower::Nothing => return Ok(value),
                Follower::Field => {
                    self.settle(value, LiteralUse::Other);
                    value.form = Form::Field;
                    continue;
                }
                Follower::Call(row) => call = Some(row),
                Follower::Other => {}
            }
            self.settle(value, LiteralUse::Other);
            self.names.truncate(before);
            value = Operand {
                has_sign: value.has_sign,
                ..Operand::new(value.first, Form::Other)
            };
        }
    }

    fn follower(&mut self, value: Operand, before: usize, call: Option<usize>) -> Done<Follower> {
        match self.on.operator() {
            Some(Operator::Dot) => return self.after_dot(value, before, call),
            Some(Operator::ParenOpen) => return self.call(value, before).map(Follower::Call),
            Some(Operator::Question) => {
                let node = self.on.leaf(NodeKind::Return)?;
                self.change(node, |node| node.flags = Node::ON_ERROR);
                self.on.step()?;
            }
            Some(Operator::BracketOpen) => self.index()?,
            _ => {
                if !self.on.eat_keyword(Keyword::As)? {
                    return Ok(Follower::Nothing);
                }
                self.needed_type(Bounds::Refused)?;
            }
        }
        Ok(Follower::Other)
    }

    fn after_dot(&mut self, value: Operand, before: usize, call: Option<usize>) -> Done<Follower> {
        if self.keyword_ahead(1) == Some(Keyword::Await) {
            self.on.step()?;
            self.on.leaf(NodeKind::Await)?;
            self.on.step()?;
            self.set_awaited(call);
            return Ok(Follower::Other);
        }
        let is_name = self.on.ahead(1).0 == TokenKind::Name;
        match self.operator_ahead(2) {
            Some(Operator::PathSeparator) if is_name => self.method_types()?,
            Some(Operator::ParenOpen) if is_name => {
                self.on.step()?;
                self.names.push(self.on.place());
                self.on.step()?;
            }
            _ if is_name || self.on.ahead(1).0 == TokenKind::Number => {
                self.field(value)?;
                return Ok(Follower::Field);
            }
            _ => {
                self.on.step()?;
                self.unexpected();
                return Ok(Follower::Other);
            }
        }
        if self.on.is_operator(Operator::ParenOpen) {
            return self.call(value, before).map(Follower::Call);
        }
        self.unexpected();
        Ok(Follower::Other)
    }

    fn set_awaited(&mut self, call: Option<usize>) {
        if let Some(call) = call
            && let Some(mark) = self.on.tree().calls.get_mut(call)
        {
            mark.is_awaited = true;
        }
    }

    /// `.name::<T>`, before the `(`.
    fn method_types(&mut self) -> Done {
        self.on.step()?;
        self.names.push(self.on.place());
        self.on.step()?;
        self.on.step()?;
        self.generics()
    }

    /// `.name` or `.0`.
    fn field(&mut self, value: Operand) -> Done {
        let receiver = TokenSpan {
            first: value.first,
            last: self.on.last(),
        };
        self.on.step()?;
        let (field, function) = (self.on.place(), self.scope.function);
        self.on.tree().field_uses.push(FieldMark {
            function,
            receiver,
            field,
            access: Access::Read,
        });
        self.names.push(field);
        self.on.step()
    }

    /// `[index]`.
    fn index(&mut self) -> Done {
        if let Some(end) = self.open_group()? {
            self.value(Mode::Plain, LiteralUse::Key)?;
            self.close_group(end)?;
        }
        Ok(())
    }

    /// Reads the arguments and writes the call. The result is its row in `Tree::calls`.
    fn call(&mut self, value: Operand, before: usize) -> Done<usize> {
        let last_name = self.names[before..].last().copied();
        let token = last_name.unwrap_or(self.on.last());
        let node = self.open_at(NodeKind::Call, token)?;
        let (function, loop_depth) = (self.scope.function, self.scope.loops);
        let tree = self.on.tree();
        let start = tree.segments.len();
        tree.segments.extend_from_slice(&self.names[before..]);
        let callee = rows(start, tree.segments.len());
        let own = tree.calls.len();
        tree.calls.push(CallMark {
            node,
            function,
            callee,
            is_partial: value.is_partial,
            arguments: Rows::default(),
            loop_depth,
            is_awaited: false,
        });
        let first = self.arguments.len();
        self.call_arguments()?;
        let count = u16::try_from(self.arguments.len() - first).unwrap_or(u16::MAX);
        let written = &mut self.on.tree().arguments;
        let arguments_start = written.len();
        written.extend(self.arguments.drain(first..));
        let arguments = rows(arguments_start, written.len());
        if let Some(mark) = self.on.tree().calls.get_mut(own) {
            mark.arguments = arguments;
        }
        self.change(node, |node| node.count = count);
        self.on.close(node);
        Ok(own)
    }

    fn call_arguments(&mut self) -> Done {
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.on.place() < end {
            let first = self.on.place();
            self.value(Mode::Plain, LiteralUse::Passed)?;
            let value = self.span_since(first);
            self.arguments.push(ArgumentMark { name: None, value });
            self.next_in_list(end)?;
        }
        self.close_group(end)
    }
}
