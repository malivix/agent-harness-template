//! Imports and exports.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    FunctionFlags, ImportKind, ImportMark, ImportNameMark, Keyword, LiteralUse, NodeKind, Operator,
    Rows, TokenKind, Visibility,
};
use super::item::{Colon, Context, Naming};
use super::word::Word;
use super::{Script, row};

/// The statement around a list of names.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Import,
    Export,
}

impl Script<'_> {
    /// An `import` statement.
    ///
    /// Two names have no token of their own. For the default of the other file the mark has the
    /// word `import`, and for the whole of `import a = require("b")` it has the `=`. Neither can
    /// be the name of an export, so nobody takes it for one.
    pub(super) fn import(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Statement)?;
        let token = self.reader.place();
        // `export import a = b.c`.
        self.is_exported = false;
        // One in a namespace says nothing about the file.
        self.exports.is_module |= self.scope.owner.is_none();
        self.reader.step()?;
        let is_type_only = self.starts_type_import();
        if is_type_only {
            self.reader.step()?;
        }
        let mut kind = if is_type_only {
            ImportKind::TypeOnly
        } else {
            ImportKind::Normal
        };
        if self.is_operator_ahead(1, Operator::Equal) {
            self.import_equals(token, kind)?;
            self.reader.close(node);
            return Ok(());
        }
        let start = row(self.reader.tree().import_names.len());
        let has_plain = self.reader.kind() != TokenKind::Text && self.imported_names(token)?;
        let names = self.names_since(start);
        if !names.is_empty() && !has_plain {
            kind = ImportKind::TypeOnly;
        }
        self.module_path(ImportMark {
            names,
            owner: self.scope.owner,
            ..ImportMark::new(token, Rows::default(), kind)
        })?;
        self.reader.close(node);
        Ok(())
    }

    /// `a, { b } from`. True when one of the names is no type. `token` is the word `import`.
    fn imported_names(&mut self, token: u32) -> Result<bool, Reason> {
        let mut has_plain = false;
        let mut goes_on = true;
        // The word of `import defer * as a` is no name.
        if self.reader.kind() == TokenKind::Name && self.is_operator_ahead(1, Operator::Star) {
            self.reader.step()?;
        } else if self.reader.kind() == TokenKind::Name {
            let here = self.reader.place();
            self.import_name(token, Some(here));
            self.reader.step()?;
            has_plain = true;
            goes_on = self.reader.eat_operator(Operator::Comma)?;
        }
        if goes_on && self.reader.is_operator(Operator::Star) {
            self.star()?;
            has_plain = true;
        } else if goes_on && self.reader.is_operator(Operator::BraceOpen) {
            has_plain |= self.name_list(Side::Import)?;
        }
        if !self.eat_word(Word::From)? {
            self.unknown_here();
        }
        Ok(has_plain)
    }

    /// `import type A from "b"`, but not `import type from "b"`.
    fn starts_type_import(&self) -> bool {
        if !self.is_word(Word::Type) {
            return false;
        }
        match self.reader.ahead(1) {
            (TokenKind::Name, _) => {
                self.word_ahead(1) != Some(Word::From) || self.reader.ahead(2).0 != TokenKind::Text
            }
            _ => {
                self.is_operator_ahead(1, Operator::BraceOpen)
                    || self.is_operator_ahead(1, Operator::Star)
            }
        }
    }

    fn import_name(&mut self, name: u32, here: Option<u32>) {
        let names = &mut self.reader.tree().import_names;
        names.push(ImportNameMark { name, here });
    }

    fn names_since(&mut self, start: u32) -> Rows {
        Rows {
            start,
            end: row(self.reader.tree().import_names.len()),
        }
    }

    /// `* as a`, or a star alone.
    fn star(&mut self) -> Result<(), Reason> {
        let star = self.reader.place();
        self.reader.step()?;
        let mut here = None;
        if self.eat_word(Word::As)? {
            here = Some(self.reader.place());
            self.reader.step()?;
        }
        self.import_name(star, here);
        Ok(())
    }

    /// `{ a as b, type c }`. True when a name in it is no type. Without a path behind it, the
    /// names are exports of this file.
    fn name_list(&mut self, side: Side) -> Result<bool, Reason> {
        let Some(mate) = self.enter_group()? else {
            return Ok(true);
        };
        let has_path = side == Side::Import || Word::of(self.token(mate + 1)) == Some(Word::From);
        let mut has_plain = false;
        while self.reader.place() < mate {
            let since = self.reader.place();
            // `type`, `type as`, `type as as` and `type as as as` are all allowed. In the third
            // one the name is `type`.
            let is_name = |offset| {
                let kind = self.reader.ahead(offset).0;
                matches!(kind, TokenKind::Name | TokenKind::Keyword | TokenKind::Text)
            };
            let is_type = self.is_word(Word::Type)
                && is_name(1)
                && (self.word_ahead(1) != Some(Word::As)
                    || !is_name(2)
                    || (self.word_ahead(2) == Some(Word::As) && is_name(3)));
            if is_type {
                self.reader.step()?;
            }
            has_plain |= !is_type;
            let name = self.reader.place();
            let value = self.reader.value();
            let is_own = self.reader.kind() == TokenKind::Name;
            self.reader.step()?;
            let mut here = None;
            if self.eat_word(Word::As)? {
                // `export { a as "b-c" }`.
                if self.reader.kind() == TokenKind::Text {
                    self.mark_literal(LiteralUse::Key);
                }
                here = Some(self.reader.place());
                self.reader.step()?;
            }
            if has_path {
                self.import_name(name, here);
            } else if is_own {
                self.exported.push(value);
                if here.is_some() {
                    self.reader
                        .tree()
                        .exports
                        .push(ImportNameMark { name, here });
                }
            }
            if self.reader.place() < mate {
                self.expect(Operator::Comma)?;
            }
            self.reader.moved(since)?;
        }
        self.leave_group(mate)?;
        Ok(has_plain)
    }

    /// `import a = require("b")` and `import a = b.c`.
    fn import_equals(&mut self, token: u32, kind: ImportKind) -> Result<(), Reason> {
        let here = self.reader.place();
        let equal = here + 1;
        self.reader.step()?;
        self.reader.step()?;
        let is_module = self.is_word(Word::Require)
            && self.is_operator_ahead(1, Operator::ParenOpen)
            && self.reader.ahead(2).0 == TokenKind::Text;
        if !is_module {
            // Another name for something inside this file or an import.
            self.expression(Context::PLAIN)?;
            return self.end_statement();
        }
        let start = row(self.reader.tree().import_names.len());
        self.import_name(equal, Some(here));
        let names = self.names_since(start);
        let path = self.path_at(self.reader.place() + 2);
        let owner = self.scope.owner;
        self.reader.tree().imports.push(ImportMark {
            names,
            owner,
            ..ImportMark::new(token, path, kind)
        });
        self.reader.step()?;
        self.reader.skip_group()?;
        self.end_statement()
    }

    /// The path of an import and its attributes, to the end of the statement.
    fn module_path(&mut self, mut mark: ImportMark) -> Result<(), Reason> {
        if self.reader.kind() != TokenKind::Text {
            self.unknown_here();
            return self.end_statement();
        }
        mark.path = self.path_at(self.reader.place());
        self.reader.tree().imports.push(mark);
        self.reader.step()?;
        let has_attributes = self.is_operator_ahead(1, Operator::BraceOpen)
            && self.is_near(0)
            && (self.reader.is_keyword(Keyword::With) || self.reader.kind() == TokenKind::Name);
        if has_attributes {
            self.reader.step()?;
            self.object(None)?;
        }
        self.end_statement()
    }

    /// An `export` statement.
    pub(super) fn export(&mut self) -> Result<(), Reason> {
        let token = self.reader.place();
        // One in a namespace says nothing about the file.
        self.exports.is_module |= self.scope.owner.is_none();
        // `export default` and declarations write their own node.
        if self.is_operator_ahead(1, Operator::BraceOpen)
            || self.is_operator_ahead(1, Operator::Star)
            || (self.word_ahead(1) == Some(Word::Type)
                && (self.is_operator_ahead(2, Operator::BraceOpen)
                    || self.is_operator_ahead(2, Operator::Star)))
        {
            return self.export_names(token);
        }
        self.reader.step()?;
        if self.reader.is_keyword(Keyword::Default) {
            return self.export_default();
        }
        if self.reader.is_operator(Operator::Equal) {
            let equal = self.reader.place();
            self.reader.step()?;
            return self.exported_value(equal);
        }
        if self.is_word(Word::As) {
            // `export as namespace A`.
            let node = self.reader.open(NodeKind::Statement)?;
            self.reader.step()?;
            self.eat_word(Word::Namespace)?;
            self.reader.step()?;
            self.end_statement()?;
            self.reader.close(node);
            return Ok(());
        }
        self.is_exported = true;
        self.statement()?;
        // Every declaration takes the mark. What did not take it cannot be exported.
        if std::mem::take(&mut self.is_exported) {
            self.unknown_here();
        }
        Ok(())
    }

    fn export_names(&mut self, token: u32) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Statement)?;
        self.reader.step()?;
        let is_type_only = self.eat_word(Word::Type)?;
        let start = row(self.reader.tree().import_names.len());
        let has_plain = if self.reader.is_operator(Operator::Star) {
            self.star()?;
            true
        } else {
            self.name_list(Side::Export)?
        };
        let names = self.names_since(start);
        if self.eat_word(Word::From)? {
            let kind = if is_type_only || (!names.is_empty() && !has_plain) {
                ImportKind::TypeOnly
            } else {
                ImportKind::Normal
            };
            self.module_path(ImportMark {
                names,
                owner: self.scope.owner,
                hands_on: true,
                ..ImportMark::new(token, Rows::default(), kind)
            })?;
        } else {
            self.end_statement()?;
        }
        self.reader.close(node);
        Ok(())
    }

    /// A value that is exported as a whole. A single name exports what it stands for, and `new` is
    /// the token that is its name for others: `default`, or the `=` of `export = a`.
    fn exported_value(&mut self, new: u32) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Statement)?;
        let (kind, value) = self.reader.ahead(0);
        let first = self.reader.place();
        self.expressions()?;
        if kind == TokenKind::Name && self.reader.place() == first + 1 {
            self.exported.push(value);
            self.is_known_as(first, new);
        }
        self.end_statement()?;
        self.reader.close(node);
        Ok(())
    }

    /// Other files know `name` as `new`.
    fn is_known_as(&mut self, name: u32, new: u32) {
        let here = Some(new);
        let exports = &mut self.reader.tree().exports;
        exports.push(ImportNameMark { name, here });
    }

    /// `export default`. A function or class without a name has the word `default` as its name,
    /// as in the language.
    fn export_default(&mut self) -> Result<(), Reason> {
        let default = self.reader.place();
        let row = self.reader.tree().items.len();
        self.default_of(default)?;
        // The item of a declaration comes before those inside of it.
        let own = self.reader.tree().items.get(row).copied();
        let is_declared = own.is_some_and(|own| own.visibility == Visibility::Public);
        if let Some(own) = own.filter(|own| is_declared && own.name != default) {
            self.is_known_as(own.name, default);
        }
        Ok(())
    }

    fn default_of(&mut self, default: u32) -> Result<(), Reason> {
        let naming = Naming::new(default, Visibility::Public);
        self.reader.step()?;
        let is_async = self.is_word(Word::Async)
            && self.is_near(1)
            && self.reader.ahead(1) == (TokenKind::Keyword, Keyword::Function.code());
        if is_async || self.reader.is_keyword(Keyword::Function) {
            return self.function_declaration(naming);
        }
        let is_abstract = self.is_word(Word::Abstract)
            && self.reader.ahead(1) == (TokenKind::Keyword, Keyword::Class.code());
        if is_abstract || self.reader.is_keyword(Keyword::Class) {
            let node = self.reader.open(NodeKind::Statement)?;
            self.eat_word(Word::Abstract)?;
            self.class(Some(naming))?;
            self.reader.close(node);
            return Ok(());
        }
        let is_interface =
            self.is_word(Word::Interface) && self.reader.ahead(1).0 == TokenKind::Name;
        if is_interface || self.reader.is_operator(Operator::At) {
            self.is_exported = true;
            self.statement()?;
            self.is_exported = false;
            return Ok(());
        }
        self.exported_value(default)
    }

    /// A function declaration. `naming` counts when it has no name of its own.
    pub(super) fn function_declaration(&mut self, naming: Naming) -> Result<(), Reason> {
        let mut flags = FunctionFlags::default();
        if self.eat_word(Word::Async)? {
            flags = flags.with(FunctionFlags::ASYNC);
        }
        let first = self.reader.place();
        self.reader.step()?;
        self.reader.eat_operator(Operator::Star)?;
        let naming = self.own_name(Some(naming))?;
        let has_body = self.function(super::function::Start {
            first,
            naming,
            flags,
            colon: Colon::Free,
        })?;
        if !has_body {
            self.end_statement()?;
        }
        Ok(())
    }
}
