//! Items: what a file, a module, a trait and an `impl` hold.

use super::super::super::facts::{
    ItemKind, ItemMark, Keyword, LiteralUse, NodeKind, Operator, TokenKind, TokenSpan, Visibility,
};
use super::expressions::Mode;
use super::scope::{Around, Scope};
use super::types::Bounds;
use super::{Done, Reader, position, words};

/// `default const async unsafe extern "C" fn`: more words never decide. It bounds the look ahead.
const MOST_WORDS: u32 = 7;

/// What an item begins with, after its visibility and attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    Function,
    Record,
    Enum,
    Alias,
    Trait,
    Impl,
    Module,
    Use,
    ExternCrate,
    ExternBlock,
    Value,
    MacroRules,
    Macro,
}

/// Where an item or the call of a macro stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stands {
    BetweenItems,
    /// In the body of a function or in a value.
    InCode,
}

/// What a keyword says about an item.
enum Said {
    Starts(Start),
    /// A later word decides.
    Open,
    NoItem,
}

impl Reader<'_> {
    /// Reads items up to `end`. Everything else there is a gap.
    pub(super) fn items(&mut self, end: u32) -> Done {
        while self.on.place() < end {
            let since = self.on.place();
            if !self.on.eat_operator(Operator::Semicolon)?
                && !self.item(Stands::BetweenItems)?
                && self.on.place() < end
            {
                self.unknown_item(end)?;
            }
            self.on.moved(since)?;
        }
        Ok(())
    }

    /// Makes one gap of all up to the next token that can start an item.
    fn unknown_item(&mut self, end: u32) -> Done {
        let first = self.on.place();
        self.on.skip_group()?;
        while self.on.place() < end
            && !self.on.is_operator(Operator::Hash)
            && !self.on.is_keyword(Keyword::Pub)
            && self.item_start().is_none()
        {
            self.on.skip_group()?;
        }
        self.gap_since(first);
        Ok(())
    }

    /// Reads an item with its attributes. Between items that can be the call of a macro. False when none is here; then only attributes and a visibility were read.
    pub(super) fn item(&mut self, stands: Stands) -> Done<bool> {
        let before = self.scope;
        self.scope.file = None;
        let is_test = self.attributes()?;
        // An attribute of the whole file or module holds on.
        let after = Scope {
            is_test: self.scope.is_test,
            ..before
        };
        self.scope.is_test |= is_test;
        let first = self.on.place();
        let visibility = self.visibility()?;
        if self.is_trait_restriction() {
            self.on.step()?;
            self.on.skip_group()?;
        }
        let is_item = if let Some(start) = self.item_start() {
            self.scope.around = Around::Items;
            self.scope.early_block = None;
            self.any_item(start, first, visibility)?;
            true
        } else {
            if self.on.place() > first {
                self.gap_since(first);
            }
            stands == Stands::BetweenItems && self.item_macro()?
        };
        self.scope = after;
        Ok(is_item)
    }

    /// `impl(crate)` before a `trait` says who can implement it.
    fn is_trait_restriction(&self) -> bool {
        if !self.on.is_keyword(Keyword::Impl) {
            return false;
        }
        let Some(behind) = self.next_beside(self.on.place() + 1) else {
            return false;
        };
        let starts = [Keyword::Trait, Keyword::Unsafe, Keyword::Const].map(Keyword::code);
        self.operator_ahead(1) == Some(Operator::ParenOpen)
            && match self.token(behind) {
                (TokenKind::Keyword, code) => starts.contains(&code),
                word => word == (TokenKind::Name, words::AUTO),
            }
    }

    fn any_item(&mut self, start: Start, first: u32, written: Visibility) -> Done {
        let own = self.scope.member_of.unwrap_or(written);
        let visibility = written.max(own);
        match start {
            Start::Function => self.function(first, visibility),
            Start::Record => self.record(first, visibility),
            Start::Enum => self.choice(first, visibility),
            Start::Alias => self.alias(first, visibility),
            Start::Trait => self.trait_item(first, visibility),
            Start::Impl => self.impl_item(first),
            Start::Module => self.module(first, visibility),
            Start::Use => self.use_item(visibility),
            Start::ExternCrate => self.extern_crate(visibility),
            Start::ExternBlock => self.extern_block(),
            Start::Value => self.value_item(first, visibility),
            Start::MacroRules => self.macro_rules(),
            Start::Macro => self.macro_item(),
        }
    }

    /// What starts here, by the first word that decides it.
    fn item_start(&self) -> Option<Start> {
        let mut offset = 0;
        while offset < MOST_WORDS {
            let next = self.on.ahead(offset + 1);
            match self.on.ahead(offset) {
                (TokenKind::Name, word) => {
                    if !matches!(
                        word,
                        words::AUTO | words::DEFAULT | words::SAFE | words::GEN
                    ) {
                        return self.item_word(word, offset);
                    }
                    if next.0 != TokenKind::Keyword && next != (TokenKind::Name, words::UNION) {
                        return None;
                    }
                }
                (TokenKind::Keyword, _) => match self.item_keyword(offset) {
                    Said::Starts(start) => return Some(start),
                    Said::NoItem => return None,
                    Said::Open => {}
                },
                (TokenKind::Text, _) if offset > 0 => {}
                _ => return None,
            }
            offset += 1;
        }
        None
    }

    fn item_word(&self, word: u32, offset: u32) -> Option<Start> {
        let (next, after) = (self.on.ahead(offset + 1), self.operator_ahead(offset + 2));
        match word {
            words::UNION if next.0 == TokenKind::Name => Some(Start::Record),
            words::MACRO_RULES if self.operator_ahead(offset + 1) == Some(Operator::Not) => {
                (self.on.ahead(offset + 2).0 == TokenKind::Name).then_some(Start::MacroRules)
            }
            words::MACRO if next.0 == TokenKind::Name => {
                let is_body = matches!(after, Some(Operator::ParenOpen | Operator::BraceOpen));
                is_body.then_some(Start::Macro)
            }
            _ => None,
        }
    }

    fn item_keyword(&self, offset: u32) -> Said {
        let is_name = self.on.ahead(offset + 1).0 == TokenKind::Name;
        let next = self.keyword_ahead(offset + 1);
        Said::Starts(match self.keyword_ahead(offset) {
            Some(Keyword::Fn) if is_name => Start::Function,
            Some(Keyword::Struct) => Start::Record,
            Some(Keyword::Enum) => Start::Enum,
            Some(Keyword::Type) => Start::Alias,
            Some(Keyword::Trait) => Start::Trait,
            Some(Keyword::Impl) => Start::Impl,
            Some(Keyword::Mod) => Start::Module,
            Some(Keyword::Use) => Start::Use,
            Some(Keyword::Static) if is_name || next == Some(Keyword::Mut) => Start::Value,
            // `lazy_static! { static ref A: B = c; }`.
            Some(Keyword::Static)
                if self.scope.macro_end.is_some() && next == Some(Keyword::Ref) =>
            {
                Start::Value
            }
            Some(Keyword::Const) if is_name => Start::Value,
            Some(Keyword::Extern) if next == Some(Keyword::Crate) => Start::ExternCrate,
            Some(Keyword::Extern) => {
                let has_text = self.on.ahead(offset + 1).0 == TokenKind::Text;
                let after = self.operator_ahead(offset + 1 + u32::from(has_text));
                if after != Some(Operator::BraceOpen) {
                    return Said::Open;
                }
                Start::ExternBlock
            }
            Some(Keyword::Const | Keyword::Async | Keyword::Unsafe) => return Said::Open,
            _ => return Said::NoItem,
        })
    }

    /// Writes an item that begins at `first` and whose name is here. [`Reader::end_item`] adds
    /// where it ends.
    pub(super) fn new_item(&mut self, kind: ItemKind, first: u32, visibility: Visibility) -> u32 {
        let name = self.on.place();
        let span = TokenSpan { first, last: name };
        let (is_local, owner) = (self.scope.is_local, self.scope.owner);
        let items = &mut self.on.tree().items;
        items.push(ItemMark {
            name,
            kind,
            visibility,
            signature: span,
            span,
            is_local,
            owner,
        });
        position(items.len() - 1)
    }

    /// The signature of the item ends before the next token.
    pub(super) fn end_signature(&mut self, item: u32) {
        let last = self.on.last();
        if let Some(item) = self.on.tree().items.get_mut(item as usize) {
            item.signature.last = last.max(item.signature.first);
        }
    }

    pub(super) fn end_item(&mut self, item: u32) {
        let last = self.on.last();
        if let Some(item) = self.on.tree().items.get_mut(item as usize) {
            item.span.last = last.max(item.span.first);
        }
    }

    /// The names in `Tree::names` from `start` on hold up to the last token.
    pub(super) fn end_names(&mut self, start: usize) {
        let last = self.on.last();
        self.on.tree().end_names(start, last);
    }

    /// Moves over the name of an item.
    pub(super) fn item_name(&mut self) -> Done {
        if self.on.kind() == TokenKind::Name {
            return self.on.step();
        }
        self.unexpected();
        Ok(())
    }

    /// Moves over the words before the one that names the form, and over that one.
    pub(super) fn skip_words(&mut self, last: Keyword) -> Done {
        while !self.on.at_end() && !self.on.eat_keyword(last)? {
            self.on.step()?;
        }
        Ok(())
    }

    /// The items between `{}` that belong to `owner`.
    pub(super) fn item_body(&mut self, owner: u32) -> Done {
        if !self.on.is_operator(Operator::BraceOpen) {
            self.unexpected();
            return Ok(());
        }
        self.scope.owner = Some(owner);
        self.on.enter()?;
        if let Some(end) = self.open_group()? {
            self.items(end)?;
            self.close_group(end)?;
        }
        self.on.leave();
        Ok(())
    }

    fn module(&mut self, first: u32, visibility: Visibility) -> Done {
        self.skip_words(Keyword::Mod)?;
        if self.operator_ahead(1) == Some(Operator::Semicolon) {
            return self.outside_module(visibility);
        }
        let item = self.new_item(ItemKind::Module, first, visibility);
        self.item_name()?;
        self.end_signature(item);
        self.scope.member_of = None;
        self.item_body(item)?;
        self.end_item(item);
        Ok(())
    }

    fn extern_block(&mut self) -> Done {
        self.skip_words(Keyword::Extern)?;
        if self.on.kind() == TokenKind::Text {
            self.literal(LiteralUse::Other)?;
        }
        self.scope.member_of = Some(Visibility::Private);
        self.on.enter()?;
        if let Some(end) = self.open_group()? {
            self.items(end)?;
            self.close_group(end)?;
        }
        self.on.leave();
        Ok(())
    }

    /// A `const` or a `static`. In a block it is a local name and no item.
    fn value_item(&mut self, first: u32, visibility: Visibility) -> Done {
        let statement = self.on.open(NodeKind::Statement)?;
        self.scope.around = Around::Expression;
        self.scope.loops = 0;
        let mut kind = ItemKind::Constant;
        // `default` and `safe` are names as well.
        while self.on.kind() != TokenKind::Name || self.on.ahead(1).0 == TokenKind::Keyword {
            if self.on.at_end() {
                break;
            }
            if self.on.is_keyword(Keyword::Mut) {
                kind = ItemKind::Variable;
            }
            self.on.step()?;
        }
        let has_name = !self.is_word(words::UNDERSCORE);
        let is_member = self.scope.member_of.is_some();
        let item = if self.scope.is_local && !is_member {
            if has_name {
                self.on.leaf(NodeKind::Define)?;
            }
            None
        } else {
            has_name.then(|| self.new_item(kind, first, visibility))
        };
        self.item_name()?;
        self.generics()?;
        if self.expect(Operator::Colon)? {
            self.needed_type(Bounds::Allowed)?;
        }
        if let Some(item) = item {
            self.end_signature(item);
        }
        if self.eat_equal()? {
            self.value(Mode::Plain, LiteralUse::Built)?;
        }
        self.where_clause()?;
        self.expect(Operator::Semicolon)?;
        self.on.close(statement);
        if let Some(item) = item {
            self.end_item(item);
        }
        Ok(())
    }
}
