//! Items that declare a type or add to one.

use super::super::super::facts::{
    ItemKind, Keyword, LiteralUse, MemberKind, MemberMark, NameReach, Operator, Rows, TokenKind,
    TokenSpan, TypeForm, TypeMark, Visibility,
};
use super::expressions::Mode;
use super::types::Bounds;
use super::{Done, Reader, rows};

impl Reader<'_> {
    fn new_type(&mut self, item: u32, form: TypeForm) -> usize {
        let tree = self.on.tree();
        let none = Rows::default();
        tree.types.push(TypeMark {
            item,
            form,
            members: none,
            bases: none,
        });
        tree.types.len() - 1
    }

    fn set_members(&mut self, mark: usize, start: usize) {
        let tree = self.on.tree();
        let members = rows(start, tree.members.len());
        if let Some(mark) = tree.types.get_mut(mark) {
            mark.members = members;
        }
    }

    fn set_bases(&mut self, mark: usize, start: usize) {
        let tree = self.on.tree();
        let bases = rows(start, tree.bases.len());
        if let Some(mark) = tree.types.get_mut(mark) {
            mark.bases = bases;
        }
    }

    /// A `struct` or a `union`.
    pub(super) fn record(&mut self, first: u32, visibility: Visibility) -> Done {
        while self.on.ahead(1).0 != TokenKind::Name && !self.on.at_end() {
            self.on.step()?;
        }
        self.on.step()?;
        let item = self.new_item(ItemKind::Type, first, visibility);
        let mark = self.new_type(item, TypeForm::Record);
        let start = self.on.tree().members.len();
        self.item_name()?;
        let names = self.type_parameters(NameReach::Until(0))?;
        self.where_clause()?;
        if self.on.is_operator(Operator::BraceOpen) {
            self.fields()?;
        } else {
            if self.on.is_operator(Operator::ParenOpen) {
                self.fields()?;
            }
            self.where_clause()?;
            self.expect(Operator::Semicolon)?;
        }
        self.set_members(mark, start);
        self.end_signature(item);
        self.end_item(item);
        self.end_names(names);
        Ok(())
    }

    /// The fields between `{}` or `()`.
    fn fields(&mut self) -> Done {
        let has_names = self.on.is_operator(Operator::BraceOpen);
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.on.place() < end {
            self.attributes()?;
            if self.on.place() >= end {
                break;
            }
            self.visibility()?;
            let name = self.on.place();
            if has_names {
                self.item_name()?;
                self.expect(Operator::Colon)?;
            }
            let written = self.needed_type(Bounds::Allowed)?;
            self.on.tree().members.push(MemberMark {
                name,
                written: Some(written),
                kind: MemberKind::Field,
            });
            if self.eat_equal()? {
                self.loose_value(LiteralUse::Built)?;
            }
            self.next_in_list(end)?;
        }
        self.close_group(end)
    }

    pub(super) fn choice(&mut self, first: u32, visibility: Visibility) -> Done {
        self.skip_words(Keyword::Enum)?;
        let item = self.new_item(ItemKind::Type, first, visibility);
        let mark = self.new_type(item, TypeForm::Choice);
        let start = self.on.tree().members.len();
        self.item_name()?;
        let names = self.type_parameters(NameReach::Until(0))?;
        self.where_clause()?;
        if !self.on.is_operator(Operator::BraceOpen) {
            self.unexpected();
        } else if let Some(end) = self.open_group()? {
            while self.on.place() < end {
                self.attributes()?;
                if self.on.place() < end {
                    self.variant()?;
                    self.next_in_list(end)?;
                }
            }
            self.close_group(end)?;
        }
        self.set_members(mark, start);
        self.end_signature(item);
        self.end_item(item);
        self.end_names(names);
        Ok(())
    }

    fn variant(&mut self) -> Done {
        self.visibility()?;
        let name = self.on.place();
        self.item_name()?;
        let first = self.on.place();
        if self.on.is_operator(Operator::BraceOpen) || self.on.is_operator(Operator::ParenOpen) {
            // They are parts of the variant and no members of the type.
            let before = self.on.tree().members.len();
            self.fields()?;
            self.on.tree().members.truncate(before);
        }
        let written = (self.on.place() > first).then(|| self.span_since(first));
        self.on.tree().members.push(MemberMark {
            name,
            written,
            kind: MemberKind::Variant,
        });
        if self.on.eat_operator(Operator::Equal)? {
            self.loose_value(LiteralUse::Built)?;
        }
        Ok(())
    }

    /// A value outside of a statement.
    fn loose_value(&mut self, usage: LiteralUse) -> Done {
        self.loose(|reader| reader.value(Mode::Plain, usage))
    }

    pub(super) fn alias(&mut self, first: u32, visibility: Visibility) -> Done {
        self.skip_words(Keyword::Type)?;
        let item = self.new_item(ItemKind::Type, first, visibility);
        // The type inside of a trait or an `impl` is a part of that one.
        if self.scope.member_of.is_none() {
            self.new_type(item, TypeForm::Alias);
        }
        self.item_name()?;
        let names = self.type_parameters(NameReach::Until(0))?;
        if self.on.eat_operator(Operator::Colon)? {
            self.any_type(Bounds::Allowed)?;
        }
        self.where_clause()?;
        if self.eat_equal()? {
            self.needed_type(Bounds::Allowed)?;
        }
        self.where_clause()?;
        self.end_signature(item);
        self.expect(Operator::Semicolon)?;
        self.end_item(item);
        self.end_names(names);
        Ok(())
    }

    pub(super) fn trait_item(&mut self, first: u32, visibility: Visibility) -> Done {
        self.skip_words(Keyword::Trait)?;
        let item = self.new_item(ItemKind::Type, first, visibility);
        let mark = self.new_type(item, TypeForm::Interface);
        let start = self.on.tree().bases.len();
        self.item_name()?;
        let names = self.type_parameters(NameReach::Until(0))?;
        // `trait A: B + C {}` and `trait A = B + C;`.
        while self.on.eat_operator(Operator::Colon)? || self.eat_equal()? {
            self.bases()?;
        }
        self.set_bases(mark, start);
        self.where_clause()?;
        self.end_signature(item);
        if self.on.is_operator(Operator::BraceOpen) {
            self.scope.member_of = Some(visibility);
            self.item_body(item)?;
        } else {
            self.expect(Operator::Semicolon)?;
        }
        self.end_item(item);
        self.end_names(names);
        Ok(())
    }

    /// `A + 'a + B`: each type is a base.
    fn bases(&mut self) -> Done {
        loop {
            let first = self.on.place();
            let is_lifetime = self.on.kind() == TokenKind::Lifetime;
            self.any_type(Bounds::Refused)?;
            if self.on.place() > first && !is_lifetime {
                let span = self.span_since(first);
                self.on.tree().bases.push(span);
            }
            if !self.on.eat_operator(Operator::Plus)? {
                return Ok(());
            }
        }
    }

    pub(super) fn impl_item(&mut self, first: u32) -> Done {
        self.skip_words(Keyword::Impl)?;
        let names = self.type_parameters(NameReach::Until(0))?;
        self.on.eat_keyword(Keyword::Const)?;
        self.on.eat_operator(Operator::Not)?;
        let first_type = self.on.place();
        let mut name = self.any_type(Bounds::Allowed)?;
        let start = self.on.tree().bases.len();
        if self.on.eat_keyword(Keyword::For)? {
            let span = TokenSpan {
                first: first_type,
                last: self.on.last().saturating_sub(1).max(first_type),
            };
            self.on.tree().bases.push(span);
            name = self.any_type(Bounds::Allowed)?;
        }
        // It can be used wherever its type can, and the types say who can use them.
        let item = self.new_item(ItemKind::Type, first, Visibility::Public);
        let is_of_trait = self.on.tree().bases.len() > start;
        let mark = self.new_type(item, TypeForm::Extension);
        self.set_bases(mark, start);
        self.where_clause()?;
        self.end_signature(item);
        // A type such as `(A, B)` or `dyn A` has no name. Then the `{` stands for it, which no
        // name can be equal to.
        let name = name.unwrap_or(self.on.place());
        if let Some(item) = self.on.tree().items.get_mut(item as usize) {
            item.name = name;
        }
        // Who can call a method of a trait is said at the trait.
        self.scope.member_of = Some(if is_of_trait {
            Visibility::Public
        } else {
            Visibility::Private
        });
        self.item_body(item)?;
        self.end_item(item);
        self.end_names(names);
        Ok(())
    }
}
