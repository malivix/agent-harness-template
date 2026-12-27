//! Interfaces, type aliases and enums.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    FunctionFlags, ItemKind, Keyword, LiteralUse, MemberKind, MemberMark, NameReach, NodeKind,
    Operator, Rows, TokenKind, TypeForm, Visibility,
};
use super::item::{Context, Naming};
use super::word::Word;
use super::{Script, row};

/// The start of a type.
struct Head {
    /// Its row in `Tree::items`.
    item: u32,
    /// Its row in `Tree::types`.
    mark: usize,
    /// Its type parameters, in `Tree::names`.
    names: usize,
}

impl Script<'_> {
    /// `interface A<T> extends B, C { ... }`.
    pub(super) fn interface(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Statement)?;
        let Head { item, mark, names } = self.type_head(TypeForm::Interface)?;
        let base = self.members.len();
        let start = row(self.reader.tree().bases.len());
        if self.reader.eat_keyword(Keyword::Extends)? {
            self.base_types()?;
        }
        let end = row(self.reader.tree().bases.len());
        self.type_members(item)?;
        self.end_signature(item);
        self.end_item(item);
        self.end_names(names);
        self.end_type(Some(mark), base, Rows { start, end });
        self.reader.close(node);
        Ok(())
    }

    /// `type A<T> = ...`.
    pub(super) fn alias(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Statement)?;
        let Head { item, mark, names } = self.type_head(TypeForm::Alias)?;
        let base = self.members.len();
        if !self.eat_equal()? {
            self.unknown_here();
        }
        let place = self.reader.place();
        let end = self.type_end(place)?;
        let mate = self.reader.mate();
        let is_record = self.reader.is_operator(Operator::BraceOpen)
            && mate.is_some_and(|mate| end == Some(mate + 1));
        let mut form = TypeForm::Alias;
        if is_record {
            form = TypeForm::Record;
            self.type_members(item)?;
        } else if let Some(end) = end
            && self.is_choice(end)?
        {
            form = TypeForm::Choice;
            self.choices(end)?;
        } else {
            self.type_span()?;
        }
        if let Some(mark) = self.reader.tree().types.get_mut(mark) {
            mark.form = form;
        }
        self.end_signature(item);
        self.end_item(item);
        self.end_names(names);
        self.end_type(Some(mark), base, Rows::default());
        self.end_statement()?;
        self.reader.close(node);
        Ok(())
    }

    /// `enum A { B, C = 1 }`.
    pub(super) fn enumeration(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Statement)?;
        self.reader.eat_keyword(Keyword::Const)?;
        let Head { item, mark, names } = self.type_head(TypeForm::Choice)?;
        let base = self.members.len();
        if !self.reader.is_operator(Operator::BraceOpen) {
            self.unknown_here();
        } else if let Some(mate) = self.enter_group()? {
            while self.reader.place() < mate {
                let since = self.reader.place();
                self.variant()?;
                if self.reader.place() < mate {
                    self.expect(Operator::Comma)?;
                }
                self.reader.moved(since)?;
            }
            self.leave_group(mate)?;
        }
        self.end_signature(item);
        self.end_item(item);
        self.end_names(names);
        self.end_type(Some(mark), base, Rows::default());
        self.reader.close(node);
        Ok(())
    }

    fn variant(&mut self) -> Result<(), Reason> {
        let Some(name) = self.member_name()? else {
            return Ok(());
        };
        self.members.push(MemberMark {
            name,
            written: None,
            kind: MemberKind::Variant,
        });
        if self.reader.eat_operator(Operator::Equal)? {
            self.expression(Context::used(LiteralUse::Built))?;
        }
        Ok(())
    }

    /// The word, the name and the type parameters.
    fn type_head(&mut self, form: TypeForm) -> Result<Head, Reason> {
        let visibility = self.take_export();
        let name = self.reader.place() + 1;
        let item = self.item(name, ItemKind::Type, visibility);
        let mark = self.type_mark(item, form);
        self.reader.step()?;
        if self.reader.kind() != TokenKind::Name {
            self.unknown_here();
        }
        self.reader.step()?;
        let names = self.type_parameters(NameReach::Until(0))?;
        Ok(Head { item, mark, names })
    }

    /// The type up to `end` is a union of literals alone, such as `"a" | "b"`.
    fn is_choice(&mut self, end: u32) -> Result<bool, Reason> {
        let mut has_literal = false;
        for token in self.reader.place()..end {
            self.reader.fuel().draw(1)?;
            let is_literal = matches!(self.token(token).0, TokenKind::Text | TokenKind::Number);
            let is_sign = self.is_at(token, Operator::BitOr) || self.is_at(token, Operator::Minus);
            if !is_literal && !is_sign {
                return Ok(false);
            }
            has_literal |= is_literal;
        }
        Ok(has_literal)
    }

    fn choices(&mut self, end: u32) -> Result<(), Reason> {
        while self.reader.place() < end && !self.reader.at_end() {
            if self.reader.kind() != TokenKind::Operator {
                self.members.push(MemberMark {
                    name: self.reader.place(),
                    written: None,
                    kind: MemberKind::Variant,
                });
            }
            self.pass_type(self.reader.place() + 1)?;
        }
        Ok(())
    }

    /// The body of an interface. Its methods are functions without a body.
    fn type_members(&mut self, item: u32) -> Result<(), Reason> {
        if !self.reader.is_operator(Operator::BraceOpen) {
            self.unknown_here();
            return Ok(());
        }
        let Some(mate) = self.enter_group()? else {
            return Ok(());
        };
        let outer = self.scope.owner.replace(item);
        while self.reader.place() < mate {
            let since = self.reader.place();
            if !self.reader.eat_operator(Operator::Comma)? {
                self.type_member()?;
                if !self.reader.is_operator(Operator::Comma) {
                    self.end_statement()?;
                }
            }
            self.reader.moved(since)?;
        }
        self.scope.owner = outer;
        self.leave_group(mate)
    }

    fn type_member(&mut self) -> Result<(), Reason> {
        if self.reader.is_operator(Operator::Semicolon) {
            return Ok(());
        }
        // `-readonly [K in A]-?: B`.
        self.eat_sign()?;
        while matches!(
            self.word_ahead(0),
            Some(Word::Readonly | Word::Get | Word::Set)
        ) && self.can_follow_modifier(1)
        {
            self.reader.step()?;
        }
        if self.starts_parameters() || self.is_constructor() {
            return self.call_signature();
        }
        if self.is_index_signature() || self.is_mapping() {
            let end = self.reader.mate().unwrap_or(self.reader.place()) + 1;
            self.pass_type(end)?;
            self.eat_sign()?;
            self.reader.eat_operator(Operator::Question)?;
            self.annotation()?;
            return Ok(());
        }
        let Some(name) = self.member_name()? else {
            return Ok(());
        };
        self.reader.eat_operator(Operator::Question)?;
        if self.starts_parameters() {
            self.member_function(
                Naming::new(name, Visibility::Public),
                FunctionFlags::default(),
            )?;
            return Ok(());
        }
        let written = self.annotation()?;
        self.members.push(MemberMark {
            name,
            written,
            kind: MemberKind::Field,
        });
        Ok(())
    }

    /// `(a: B): C` and `new (a: B): C` have no name.
    fn call_signature(&mut self) -> Result<(), Reason> {
        self.reader.eat_keyword(Keyword::New)?;
        self.type_parameters(NameReach::Function)?;
        let end = self.reader.mate().unwrap_or(self.reader.place()) + 1;
        self.pass_type(end)?;
        self.annotation()?;
        Ok(())
    }

    fn eat_sign(&mut self) -> Result<(), Reason> {
        if !self.reader.eat_operator(Operator::Minus)? {
            self.reader.eat_operator(Operator::Plus)?;
        }
        Ok(())
    }

    fn is_constructor(&self) -> bool {
        self.reader.is_keyword(Keyword::New)
            && (self.is_operator_ahead(1, Operator::ParenOpen)
                || self.is_operator_ahead(1, Operator::Less))
    }

    fn is_mapping(&self) -> bool {
        self.reader.is_operator(Operator::BracketOpen)
            && self.reader.ahead(1).0 == TokenKind::Name
            && self.reader.ahead(2) == (TokenKind::Keyword, Keyword::In.code())
    }
}
