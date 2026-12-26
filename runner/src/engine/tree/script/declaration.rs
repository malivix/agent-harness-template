//! Variables and modules.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ItemKind, Keyword, LiteralUse, NodeKind, Operator, TokenKind, Visibility,
};
use super::Script;
use super::item::{Context, Naming};
use super::pattern::Target;
use super::scope::Place;
use super::word::Word;

impl Script<'_> {
    /// `const a: B = 1, { c } = d;` as a statement.
    pub(super) fn variables(&mut self) -> Result<(), Reason> {
        let node = self.reader.open(NodeKind::Statement)?;
        self.declarators()?;
        self.end_statement()?;
        self.reader.close(node);
        Ok(())
    }

    /// The same without its end. The reader stands at the first word.
    pub(super) fn declarators(&mut self) -> Result<(), Reason> {
        let visibility = self.take_export();
        let target = self.variable_word(visibility)?;
        loop {
            if self.reader.kind() == TokenKind::Name {
                self.declarator(target, visibility)?;
            } else {
                self.target(target)?;
                self.annotation()?;
                if self.eat_equal()? {
                    self.expression(Context::PLAIN)?;
                }
            }
            if !self.reader.eat_operator(Operator::Comma)? {
                return Ok(());
            }
        }
    }

    /// Moves over `const`, `let`, `var`, `using` or `await using`. Outside of functions each
    /// name behind it is an item.
    pub(super) fn variable_word(&mut self, visibility: Visibility) -> Result<Target, Reason> {
        let mut kind = ItemKind::Variable;
        if self.reader.is_keyword(Keyword::Const) {
            kind = ItemKind::Constant;
        } else if self.reader.is_keyword(Keyword::Await) {
            self.reader.leaf(NodeKind::Await)?;
            self.reader.step()?;
        }
        self.reader.step()?;
        Ok(if self.scope.place == Place::Function {
            Target::LOCAL
        } else {
            Target::item(kind, visibility)
        })
    }

    fn declarator(&mut self, target: Target, visibility: Visibility) -> Result<(), Reason> {
        let token = self.reader.place();
        let item = self.name(target)?;
        self.reader.eat_operator(Operator::Not)?;
        self.annotation()?;
        if let Some(item) = item {
            self.end_signature(item);
        }
        if self.eat_equal()? {
            let naming = Naming {
                item,
                ..Naming::new(token, visibility)
            };
            self.follow_exports(token, |script| {
                script.expression(Context {
                    naming: Some(naming),
                    ..Context::PLAIN
                })
            })?;
        }
        if let Some(item) = item {
            self.end_item(item);
        }
        Ok(())
    }

    /// True at `const a`, `let [a]` and `using a`.
    pub(super) fn starts_variables(&self) -> bool {
        let is_using = |offset| {
            self.word_ahead(offset) == Some(Word::Using)
                && self.reader.ahead(offset + 1).0 == TokenKind::Name
                && !matches!(
                    self.word_ahead(offset + 1),
                    Some(Word::Of | Word::As | Word::Satisfies)
                )
                && self.is_near(offset + 1)
        };
        match self.reader.keyword() {
            Some(Keyword::Var) => true,
            // `const enum A {}` declares a type.
            Some(Keyword::Const) => {
                self.reader.ahead(1) != (TokenKind::Keyword, Keyword::Enum.code())
            }
            Some(Keyword::Let) => {
                matches!(self.reader.ahead(1).0, TokenKind::Name | TokenKind::Keyword)
                    && self.reader.ahead(1) != (TokenKind::Keyword, Keyword::In.code())
                    && self.reader.ahead(1) != (TokenKind::Keyword, Keyword::Instanceof.code())
                    || self.is_operator_ahead(1, Operator::BracketOpen)
                    || self.is_operator_ahead(1, Operator::BraceOpen)
            }
            Some(Keyword::Await) => is_using(1) && self.is_near(1),
            Some(_) => false,
            None => is_using(0),
        }
    }

    /// `namespace A.B { ... }`, `module "a" { ... }` and `global { ... }`.
    pub(super) fn module(&mut self) -> Result<(), Reason> {
        let visibility = self.take_export();
        let is_global = self.is_word(Word::Global);
        let name = self.reader.place() + u32::from(!is_global);
        let item = self.item(name, ItemKind::Module, visibility);
        self.reader.step()?;
        if !is_global {
            if self.reader.kind() == TokenKind::Text {
                self.mark_literal(LiteralUse::Key);
            }
            self.reader.step()?;
        }
        while self.reader.eat_operator(Operator::Dot)? {
            self.reader.step()?;
        }
        self.end_signature(item);
        if self.reader.is_operator(Operator::BraceOpen) {
            let outer = self.scope.owner.replace(item);
            let node = self.reader.open(NodeKind::Block)?;
            self.block_inside()?;
            self.reader.close(node);
            self.scope.owner = outer;
        } else {
            self.end_statement()?;
        }
        self.end_item(item);
        Ok(())
    }
}
