//! Functions with a name.

use super::super::super::facts::{
    FunctionFlags, FunctionMark, ItemKind, Keyword, NameReach, NodeKind, Operator, ParameterKind,
    ParameterMark, Rows, TokenKind, TokenSpan, Visibility,
};
use super::scope::Around;
use super::types::Bounds;
use super::{Done, Reader, position, rows, words};

impl Reader<'_> {
    pub(super) fn function(&mut self, first: u32, visibility: Visibility) -> Done {
        let mut flags = FunctionFlags::default();
        while !self.on.at_end() && !self.on.eat_keyword(Keyword::Fn)? {
            if self.on.is_keyword(Keyword::Async) {
                flags = flags.with(FunctionFlags::ASYNC);
            } else if self.on.kind() == TokenKind::Text {
                self.literal(super::LiteralUse::Other)?;
                continue;
            }
            self.on.step()?;
        }
        if visibility != Visibility::Private {
            flags = flags.with(FunctionFlags::PUBLIC);
        }
        if self.scope.is_test {
            flags = flags.with(FunctionFlags::TEST);
        }
        let node = self.on.open(NodeKind::Function)?;
        let item = self.new_item(ItemKind::Function, first, visibility);
        let name = self.on.place();
        let functions = &mut self.on.tree().functions;
        functions.push(FunctionMark {
            node,
            name,
            span: TokenSpan { first, last: name },
            owner: None,
            item,
            parameters: Rows::default(),
            result: None,
            flags,
        });
        let own = position(functions.len() - 1);
        let owner = self.scope.owner;
        self.scope.function = Some(own);
        self.scope.owner = Some(item);
        self.scope.member_of = None;
        self.scope.around = Around::Signature;
        self.scope.loops = 0;
        self.item_name()?;
        self.type_parameters(NameReach::Function)?;
        let start = self.on.tree().parameters.len();
        self.parameters()?;
        let parameters = rows(start, self.on.tree().parameters.len());
        let result = self.result()?;
        self.where_clause()?;
        self.end_signature(item);
        let has_body = self.function_body()?;
        self.on.close(node);
        let count = u16::try_from(parameters.len()).unwrap_or(u16::MAX);
        self.change(node, |node| node.count = count);
        self.end_item(item);
        let last = self.on.last().max(name);
        if let Some(mark) = self.on.tree().functions.get_mut(own as usize) {
            mark.span.last = last;
            mark.owner = owner;
            mark.parameters = parameters;
            mark.result = result;
            if !has_body {
                mark.flags = mark.flags.with(FunctionFlags::NO_BODY);
            }
        }
        Ok(())
    }

    /// The type behind `->`.
    pub(super) fn result(&mut self) -> Done<Option<TokenSpan>> {
        if !self.on.eat_operator(Operator::ThinArrow)? {
            return Ok(None);
        }
        self.needed_type(Bounds::Allowed).map(Some)
    }

    /// False when a `;` stands for the body.
    fn function_body(&mut self) -> Done<bool> {
        let early = self.scope.early_block.take();
        if self.on.is_operator(Operator::BraceOpen) {
            self.block(early)?;
            return Ok(true);
        }
        if let Some(block) = early {
            self.on.close(block);
        }
        self.expect(Operator::Semicolon)?;
        Ok(false)
    }

    fn parameters(&mut self) -> Done {
        if !self.on.is_operator(Operator::ParenOpen) {
            self.unexpected();
            return Ok(());
        }
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.on.place() < end {
            self.attributes()?;
            if self.on.place() < end {
                self.parameter()?;
                self.next_in_list(end)?;
            }
        }
        self.close_group(end)
    }

    fn parameter(&mut self) -> Done {
        let (name, mut kind) = if self.on.is_operator(Operator::Ellipsis) {
            self.on.step()?;
            (None, ParameterKind::Rest)
        } else if self.receiver()? {
            (Some(self.on.last()), ParameterKind::Receiver)
        } else {
            (self.parameter_name()?, ParameterKind::Needed)
        };
        let mut written = None;
        if self.on.eat_operator(Operator::Colon)? {
            let first = self.on.place();
            if self.on.eat_operator(Operator::Ellipsis)? {
                kind = ParameterKind::Rest;
                written = Some(self.span_since(first));
            } else {
                written = Some(self.needed_type(Bounds::Allowed)?);
            }
        } else if kind == ParameterKind::Needed {
            // Only the oldest edition has parameters without a name.
            self.unexpected();
        }
        self.on.tree().parameters.push(ParameterMark {
            name,
            written,
            kind,
        });
        Ok(())
    }

    /// Moves over `self`, `mut self`, `&self` or `&'a mut self`.
    fn receiver(&mut self) -> Done<bool> {
        let mut offset = 0;
        if self.on.is_operator(Operator::BitAnd) {
            offset = 1 + u32::from(self.on.ahead(1).0 == TokenKind::Lifetime);
        }
        offset += u32::from(self.keyword_ahead(offset) == Some(Keyword::Mut));
        if self.keyword_ahead(offset) != Some(Keyword::SelfValue)
            || self.operator_ahead(offset + 1) == Some(Operator::PathSeparator)
        {
            return Ok(false);
        }
        for _ in 0..=offset {
            self.on.step()?;
        }
        Ok(true)
    }

    /// Reads the pattern before the type. The names in one that is more than a name are made in
    /// a first statement of the body, because the mark of a parameter has room for one name.
    fn parameter_name(&mut self) -> Done<Option<u32>> {
        let offset = u32::from(self.on.is_keyword(Keyword::Mut));
        let is_name = self.on.ahead(offset).0 == TokenKind::Name
            && self.operator_ahead(offset + 1) == Some(Operator::Colon);
        if !is_name {
            self.loose(Self::parameter_pattern)?;
            return Ok(None);
        }
        if offset == 1 {
            self.on.step()?;
        }
        let name = (!self.is_word(words::UNDERSCORE)).then(|| self.on.place());
        self.on.step()?;
        Ok(name)
    }
}
