//! Object literals, and the names of members in general.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    FunctionFlags, LiteralUse, NameMark, NameReach, Operator, TokenKind, Visibility,
};
use super::Script;
use super::function::Start;
use super::item::{Colon, Context, Naming};
use super::scope::Place;
use super::word::Word;

impl Script<'_> {
    /// `{ a, b: 1, ["c"]: 2, d() {}, get e() {}, ...f }`.
    pub(super) fn object(&mut self) -> Result<(), Reason> {
        let Some(mate) = self.enter_group()? else {
            return Ok(());
        };
        let outer = self.scope.place;
        if outer == Place::File {
            self.scope.place = Place::Object;
        }
        while self.reader.place() < mate {
            let since = self.reader.place();
            self.property()?;
            if self.reader.place() < mate {
                self.expect(Operator::Comma)?;
            }
            self.reader.moved(since)?;
        }
        self.scope.place = outer;
        self.leave_group(mate)
    }

    fn property(&mut self) -> Result<(), Reason> {
        if self.reader.eat_operator(Operator::Ellipsis)? {
            return self.expression(Context::used(LiteralUse::Built));
        }
        let mut flags = FunctionFlags::default();
        while matches!(
            self.word_ahead(0),
            Some(Word::Async | Word::Get | Word::Set)
        ) && self.can_follow_modifier(1)
        {
            if self.is_word(Word::Async) {
                flags = flags.with(FunctionFlags::ASYNC);
            }
            self.reader.step()?;
        }
        self.reader.eat_operator(Operator::Star)?;
        let is_name = self.reader.kind() == TokenKind::Name;
        let Some(name) = self.member_name()? else {
            return Ok(());
        };
        if self.starts_parameters() {
            return self.method(name, flags, Visibility::Private);
        }
        if self.reader.eat_operator(Operator::Colon)? {
            return self.expression(Self::property_context(name, Visibility::Private));
        }
        if is_name {
            self.mark_field(name);
        } else {
            self.unknown_here();
        }
        Ok(())
    }

    /// Notes that the name at `token` stands for a member too.
    pub(super) fn mark_field(&mut self, token: u32) {
        let reach = NameReach::Field;
        self.reader.tree().names.push(NameMark { token, reach });
    }

    /// A function in an object that must have a body.
    fn method(
        &mut self,
        token: u32,
        flags: FunctionFlags,
        visibility: Visibility,
    ) -> Result<(), Reason> {
        if !self.member_function(token, flags, visibility)? {
            self.unknown_here();
        }
        Ok(())
    }

    /// A method, from its parameters on. False when it has no body.
    pub(super) fn member_function(
        &mut self,
        token: u32,
        flags: FunctionFlags,
        visibility: Visibility,
    ) -> Result<bool, Reason> {
        self.function(Start {
            first: token,
            naming: Some(Naming {
                token,
                item: None,
                visibility,
            }),
            flags,
            colon: Colon::Free,
        })
    }

    pub(super) fn starts_parameters(&self) -> bool {
        self.reader.is_operator(Operator::ParenOpen) || self.reader.is_operator(Operator::Less)
    }

    /// Moves over the name of a member. The result is its first token: for `[a.b]` the bracket.
    pub(super) fn member_name(&mut self) -> Result<Option<u32>, Reason> {
        let place = self.reader.place();
        let kind = self.reader.kind();
        if self.reader.is_operator(Operator::BracketOpen) {
            self.index()?;
            return Ok(Some(place));
        }
        if matches!(kind, TokenKind::Number | TokenKind::Text) {
            self.mark_literal(LiteralUse::Key);
        } else if !matches!(kind, TokenKind::Name | TokenKind::Keyword) {
            self.unknown_here();
            return Ok(None);
        }
        self.reader.step()?;
        Ok(Some(place))
    }

    /// The word here changes the member behind it and is not its name.
    pub(super) fn can_follow_modifier(&self, offset: u32) -> bool {
        let (kind, _) = self.reader.ahead(offset);
        let starts_name = matches!(
            kind,
            TokenKind::Name | TokenKind::Keyword | TokenKind::Text | TokenKind::Number
        ) || self.is_operator_ahead(offset, Operator::BracketOpen)
            || self.is_operator_ahead(offset, Operator::BraceOpen)
            || self.is_operator_ahead(offset, Operator::Star);
        // Only these three can stand on a line of their own.
        let can_break = matches!(
            self.word_ahead(offset - 1),
            Some(Word::Static | Word::Get | Word::Set)
        );
        starts_name && (can_break || self.is_near(offset))
    }
}
