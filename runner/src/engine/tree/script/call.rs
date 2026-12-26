//! Calls of every form: `f(x)`, `new F(x)`, `` f`x` ``, `import("x")` and `require("x")`.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ArgumentMark, CallMark, ImportKind, ImportMark, Keyword, LiteralUse, Node, NodeKind, Operator,
    Rows, TokenKind, TokenSpan,
};
use super::item::Context;
use super::literal::expected_argument;
use super::operand::{Operand, Suffixes, Written};
use super::scope::Place;
use super::word::Word;
use super::{Script, row, settle};

impl Script<'_> {
    /// The arguments behind a callee.
    pub(super) fn call(&mut self, operand: &mut Operand) -> Result<(), Reason> {
        self.loaded_module(operand);
        self.call_with(operand, Self::arguments)
    }

    pub(super) fn tagged_template(&mut self, operand: &mut Operand) -> Result<(), Reason> {
        self.call_with(operand, |script, _| {
            if script.reader.kind() == TokenKind::TemplateStart {
                script.template()?;
            } else {
                script.mark_literal(LiteralUse::Passed);
                script.reader.step()?;
            }
            Ok(Rows::default())
        })
    }

    /// `new a.b(x)`, `new a` and `new.target`. The reader stands at `new`. The result is the row
    /// of the call.
    pub(super) fn new_value(&mut self) -> Result<Option<u32>, Reason> {
        self.reader.enter()?;
        self.reader.step()?;
        let mut made = None;
        if self.reader.eat_operator(Operator::Dot)? {
            self.reader.step()?;
        } else {
            let first = self.reader.place();
            let mut operand = self.value(Context::PLAIN, first)?;
            self.suffixes(&mut operand, Suffixes::NoCall)?;
            if self.reader.is_operator(Operator::ParenOpen) {
                self.call_with(&mut operand, Self::arguments)?;
            } else {
                self.call_with(&mut operand, |_, _| Ok(Rows::default()))?;
            }
            self.segments.truncate(operand.base);
            made = operand.call;
            let call = made.map(|call| call as usize);
            let call = call.and_then(|call| self.reader.tree().calls.get(call).copied());
            if let Some(node) = call.and_then(|call| self.reader.node(call.node)) {
                node.flags = Node::NEW;
            }
        }
        self.reader.leave();
        Ok(made)
    }

    /// Writes a call around what `inside` reads.
    fn call_with(
        &mut self,
        operand: &mut Operand,
        inside: impl FnOnce(&mut Self, &Operand) -> Result<Rows, Reason>,
    ) -> Result<(), Reason> {
        if let Written::Field(field) = operand.written {
            // A method that is called is no use of a field.
            self.reader.tree().field_uses.truncate(field as usize);
        }
        let token = operand.name.unwrap_or(self.reader.last());
        let node = self.reader.open(NodeKind::Call)?;
        if let Some(node) = self.reader.node(node) {
            node.token = token;
        }
        let callee = {
            let list = &mut self.reader.tree().segments;
            let start = row(list.len());
            list.extend_from_slice(self.segments.get(operand.base..).unwrap_or_default());
            Rows {
                start,
                end: row(list.len()),
            }
        };
        let (function, loop_depth) = (self.scope.function, self.scope.loops);
        let calls = &mut self.reader.tree().calls;
        let call = calls.len();
        calls.push(CallMark {
            node,
            function,
            callee,
            is_partial: operand.is_partial,
            arguments: Rows::default(),
            loop_depth,
            is_awaited: false,
        });
        let arguments = inside(self, operand)?;
        self.reader.close(node);
        if let Some(node) = self.reader.node(node) {
            node.count = u16::try_from(arguments.len()).unwrap_or(u16::MAX);
        }
        if let Some(mark) = self.reader.tree().calls.get_mut(call) {
            mark.arguments = arguments;
        }
        self.end_chain(operand);
        operand.call = Some(row(call));
        Ok(())
    }

    fn arguments(&mut self, operand: &Operand) -> Result<Rows, Reason> {
        let expected = self.expected(operand);
        let base = self.arguments.len();
        if let Some(mate) = self.enter_group()? {
            let mut number = 0;
            while self.reader.place() < mate {
                let first = self.reader.place();
                self.expression(Context::used(if expected == Some(number) {
                    LiteralUse::Expected
                } else {
                    LiteralUse::Passed
                }))?;
                number += 1;
                let last = self.reader.last().max(first);
                self.arguments.push(ArgumentMark {
                    name: None,
                    value: TokenSpan { first, last },
                });
                if self.reader.place() < mate {
                    self.expect(Operator::Comma)?;
                }
                self.reader.moved(first)?;
            }
            self.leave_group(mate)?;
        }
        Ok(settle(
            &mut self.arguments,
            base,
            &mut self.reader.tree().arguments,
        ))
    }

    fn expected(&self, operand: &Operand) -> Option<u32> {
        let first = *self.segments.get(operand.base)?;
        let first = (!operand.is_partial).then(|| self.reader.text(first));
        expected_argument(first, self.reader.text(operand.name?))
    }

    /// Writes the import of `import("x")` and `require("x")`. The reader stands at the bracket.
    fn loaded_module(&mut self, operand: &Operand) {
        let token = operand.first;
        let is_import = self.token(token) == (TokenKind::Keyword, Keyword::Import.code());
        let is_require = Word::of(self.token(token)) == Some(Word::Require);
        let is_alone = operand.name == Some(token) && !operand.is_partial;
        // `import("./" + name)` has no path that a reader can know.
        let has_path = self.reader.ahead(1).0 == TokenKind::Text
            && (self.is_operator_ahead(2, Operator::ParenClose)
                || self.is_operator_ahead(2, Operator::Comma));
        if !(is_import || is_require) || !is_alone || !has_path {
            return;
        }
        let path = self.path_at(self.reader.place() + 1);
        let kind = if self.scope.place == Place::Function {
            ImportKind::Late
        } else {
            ImportKind::Normal
        };
        let owner = self.scope.owner;
        self.reader.tree().imports.push(ImportMark {
            owner,
            ..ImportMark::new(token, path, kind)
        });
    }

    /// The path of an import: the one token of its text.
    pub(super) fn path_at(&mut self, token: u32) -> Rows {
        let segments = &mut self.reader.tree().segments;
        segments.push(token);
        Rows {
            start: row(segments.len() - 1),
            end: row(segments.len()),
        }
    }
}
