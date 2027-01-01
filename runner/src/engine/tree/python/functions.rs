//! Functions and their parameters.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    FunctionFlags, FunctionMark, ItemKind, Keyword, NodeKind, Operator, ParameterKind,
    ParameterMark, TokenKind, TokenSpan, Visibility,
};
use super::context::Scope;
use super::{Python, row, rows};

impl Python<'_> {
    /// A function from `async` or `def` to the last token of its body. `leading` is what its first
    /// parameter is when it stands in a class.
    pub(super) fn function(&mut self, leading: ParameterKind) -> Result<(), Reason> {
        let first = self.reader.place();
        self.reader.eat_keyword(Keyword::Async)?;
        self.reader.step()?;
        if self.reader.kind() != TokenKind::Name {
            self.unknown();
            return self.end_line();
        }
        let outer = self.context;
        let leading = if outer.scope == Scope::Class {
            leading
        } else {
            ParameterKind::Needed
        };
        let node = self.reader.open(NodeKind::Function)?;
        let mut flags = self.flags(first);
        if outer.scope == Scope::Class && leading == ParameterKind::Needed {
            flags = flags.with(FunctionFlags::STATIC_METHOD);
        }
        let item = self.add_item(first, ItemKind::Function);
        let name = self.reader.place();
        let functions = &mut self.reader.tree().functions;
        functions.push(FunctionMark {
            node,
            name,
            span: TokenSpan { first, last: name },
            owner: outer.owner,
            item,
            parameters: rows(0, 0),
            result: None,
            flags,
        });
        let own = row(functions.len()) - 1;
        self.context = outer.in_function(own, item);
        let scope = self.names.enter();
        self.reader.step()?;
        // What the head computes stands first in the block, so that it counts for the function.
        let block = self.reader.open(NodeKind::Block)?;
        let nodes = self.reader.tree().nodes.len();
        self.type_parameters_of_function()?;
        let start = self.reader.tree().parameters.len();
        self.parameters(leading)?;
        let parameters = rows(start, self.reader.tree().parameters.len());
        let result = self.result()?;
        let signature = TokenSpan {
            first,
            last: self.reader.last(),
        };
        if self.reader.tree().nodes.len() == nodes {
            let here = self.reader.place();
            if let Some(block) = self.reader.node(block) {
                block.token = here;
            }
        }
        self.body(block)?;
        self.reader.close(node);
        self.set_count(node, parameters.len());
        self.names.leave(&scope);
        self.context = outer;
        let span = TokenSpan {
            first,
            last: self.end,
        };
        let tree = self.reader.tree();
        if let Some(function) = tree.functions.get_mut(own as usize) {
            function.span = span;
            function.parameters = parameters;
            function.result = result;
        }
        if let Some(item) = tree.items.get_mut(item as usize) {
            item.signature = signature;
            item.span = span;
        }
        Ok(())
    }

    /// What the name and the place say of a function from `first` on. The reader stands at the
    /// name.
    fn flags(&self, first: u32) -> FunctionFlags {
        let name = self.reader.place();
        let mut flags = FunctionFlags::default();
        if self.visibility(name) == Visibility::Public {
            flags = flags.with(FunctionFlags::PUBLIC);
        }
        // Only `async` can stand before `def`.
        if name > first + 1 {
            flags = flags.with(FunctionFlags::ASYNC);
        }
        if self.context.function.is_none() && is_test(self.reader.text(name)) {
            flags = flags.with(FunctionFlags::TEST);
        }
        flags
    }

    /// Who can use the name at `token`. A leading `_` says "not for others", but not in a name
    /// of the language such as `__init__`.
    pub(super) fn visibility(&self, token: u32) -> Visibility {
        let name = self.reader.text(token);
        let is_own = name.starts_with(b"_") && !(name.starts_with(b"__") && name.ends_with(b"__"));
        if self.context.is_public && !is_own {
            Visibility::Public
        } else {
            Visibility::Private
        }
    }

    fn type_parameters_of_function(&mut self) -> Result<(), Reason> {
        if self.is(Operator::BracketOpen) {
            self.below(NodeKind::Statement, |own| own.type_parameters(None))?;
        }
        Ok(())
    }

    fn result(&mut self) -> Result<Option<TokenSpan>, Reason> {
        if !self.eat(Operator::ThinArrow)? {
            return Ok(None);
        }
        let first = self.reader.place();
        self.loose()?;
        let last = self.reader.last().max(first);
        Ok(Some(TokenSpan { first, last }))
    }

    /// The parameters in their brackets.
    fn parameters(&mut self, leading: ParameterKind) -> Result<(), Reason> {
        let end = match self.reader.mate() {
            Some(end) if self.is(Operator::ParenOpen) => end,
            _ => {
                self.unknown();
                return Ok(());
            }
        };
        self.reader.step()?;
        let mut kind = leading;
        while self.reader.place() < end {
            let is_star = self.eat(Operator::Star)?;
            if is_star || self.eat(Operator::Power)? {
                kind = ParameterKind::Rest;
            }
            if self.reader.kind() == TokenKind::Name {
                self.parameter(kind)?;
            } else if is_star {
                // A star alone says that names follow.
                if !self.is(Operator::Comma) || self.reader.place() + 1 >= end {
                    self.unknown();
                }
            } else if kind == ParameterKind::Rest {
                self.unknown();
            } else if !self.eat(Operator::Slash)? {
                break;
            }
            kind = ParameterKind::Needed;
            if !self.eat(Operator::Comma)? {
                break;
            }
        }
        self.leave_group(end)
    }

    /// `name: type = default`. The kind is what is known before the default.
    fn parameter(&mut self, kind: ParameterKind) -> Result<(), Reason> {
        let name = self.reader.place();
        let number = self.reader.value();
        self.names.make(number);
        self.reader.step()?;
        let mut written = None;
        if self.eat(Operator::Colon)? {
            let first = self.reader.place();
            self.eat(Operator::Star)?;
            self.loose()?;
            let last = self.reader.last().max(first);
            written = Some(TokenSpan { first, last });
        }
        let has_default = self.eat(Operator::Equal)?;
        if has_default {
            self.loose()?;
        }
        if kind == ParameterKind::Receiver {
            self.context.receiver = Some(number);
        }
        let kind = if has_default && kind == ParameterKind::Needed {
            ParameterKind::Optional
        } else {
            kind
        };
        self.reader.tree().parameters.push(ParameterMark {
            name: Some(name),
            written,
            kind,
        });
        Ok(())
    }
}

/// The rule by which pytest and unittest collect functions, without `testing` and its like.
fn is_test(name: &[u8]) -> bool {
    name.strip_prefix(b"test")
        .is_some_and(|rest| !rest.first().is_some_and(u8::is_ascii_lowercase))
}
