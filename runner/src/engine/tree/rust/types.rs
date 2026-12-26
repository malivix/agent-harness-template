//! Types, bounds and lists of types. They leave no nodes, except for the expressions inside
//! them, such as the length of an array.

use super::super::super::facts::{Keyword, LiteralUse, Operator, TokenKind, TokenSpan};
use super::expressions::Mode;
use super::{Done, Reader, position, words};

/// Whether `A + B` is one type here. Behind `as` the `+` is a sum.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bounds {
    Allowed,
    Refused,
}

impl Reader<'_> {
    /// Reads a type. The result is the last name of its path, through `&`, `*` and `()`. When no
    /// type is here, nothing moves.
    pub(super) fn any_type(&mut self, bounds: Bounds) -> Done<Option<u32>> {
        self.on.enter()?;
        let mut name = self.one_type()?;
        while bounds == Bounds::Allowed && self.on.is_operator(Operator::Plus) {
            self.on.step()?;
            self.one_type()?;
            name = None;
        }
        self.on.leave();
        Ok(name)
    }

    /// Reads a type that must be here.
    pub(super) fn needed_type(&mut self, bounds: Bounds) -> Done<TokenSpan> {
        let first = self.on.place();
        self.any_type(bounds)?;
        if self.on.place() == first {
            self.unexpected();
        }
        Ok(self.span_since(first))
    }

    fn one_type(&mut self) -> Done<Option<u32>> {
        let is_plain = self.type_prefix()?;
        let name = match self.on.ahead(0) {
            (TokenKind::Name, _) => self.type_path()?,
            (TokenKind::Keyword, _) if self.is_path_name() => self.type_path()?,
            (TokenKind::Keyword, _) if self.on.is_keyword(Keyword::Fn) => {
                self.on.step()?;
                self.type_list()?;
                self.type_result()?;
                None
            }
            (TokenKind::Operator, code) => self.marked_type(Operator::from_code(code))?,
            _ => None,
        };
        Ok(name.filter(|_| is_plain))
    }

    /// Moves over what stands before a type. False when it is another type then, such as `dyn`.
    fn type_prefix(&mut self) -> Done<bool> {
        let mut is_plain = true;
        loop {
            match self.on.ahead(0) {
                (TokenKind::Lifetime, _) => {}
                (TokenKind::Text, _) if !is_plain => {
                    self.literal(LiteralUse::Other)?;
                    continue;
                }
                (TokenKind::Operator, code) => match Operator::from_code(code) {
                    Some(
                        Operator::BitAnd
                        | Operator::And
                        | Operator::Star
                        | Operator::Question
                        | Operator::Tilde,
                    ) => {}
                    // `[const] Trait`.
                    Some(Operator::BracketOpen)
                        if self.keyword_ahead(1) == Some(Keyword::Const)
                            && self.operator_ahead(2) == Some(Operator::BracketClose) =>
                    {
                        self.on.skip_group()?;
                        continue;
                    }
                    _ => return Ok(is_plain),
                },
                (TokenKind::Keyword, code) => match Keyword::from_code(code) {
                    Some(Keyword::Mut | Keyword::Const) => {}
                    Some(
                        Keyword::Dyn
                        | Keyword::Impl
                        | Keyword::Unsafe
                        | Keyword::Extern
                        | Keyword::Async,
                    ) => is_plain = false,
                    Some(Keyword::For | Keyword::Use)
                        if self.operator_ahead(1) == Some(Operator::Less) =>
                    {
                        is_plain = false;
                        self.on.step()?;
                        self.generics()?;
                        continue;
                    }
                    _ => return Ok(is_plain),
                },
                _ => return Ok(is_plain),
            }
            self.on.step()?;
        }
    }

    /// A type that starts with a sign.
    fn marked_type(&mut self, sign: Option<Operator>) -> Done<Option<u32>> {
        match sign {
            Some(Operator::ParenOpen) => self.type_list(),
            Some(Operator::BracketOpen) => {
                self.array_type()?;
                Ok(None)
            }
            Some(Operator::Not) => {
                self.on.step()?;
                Ok(None)
            }
            Some(Operator::PathSeparator | Operator::Less | Operator::ShiftLeft) => {
                self.type_path()
            }
            _ => Ok(None),
        }
    }

    /// `[T]` or `[T; length]`.
    fn array_type(&mut self) -> Done {
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        self.needed_type(Bounds::Allowed)?;
        if self.on.eat_operator(Operator::Semicolon)? {
            self.length(end)?;
        }
        self.close_group(end)
    }

    /// A value inside a type, up to `end`. Plain sums of names and numbers leave no statement.
    fn length(&mut self, end: u32) -> Done {
        let first = self.on.place();
        let is_plain = |token| match self.token(token) {
            (TokenKind::Name | TokenKind::Number, _) => true,
            (TokenKind::Operator, code) => matches!(
                Operator::from_code(code),
                Some(
                    Operator::PathSeparator
                        | Operator::Plus
                        | Operator::Minus
                        | Operator::Star
                        | Operator::Slash
                        | Operator::ShiftLeft
                )
            ),
            (TokenKind::Keyword, code) => matches!(
                Keyword::from_code(code),
                Some(Keyword::SelfType | Keyword::Crate | Keyword::Super | Keyword::SelfValue)
            ),
            _ => false,
        };
        let plain = (first..end).take_while(|&token| is_plain(token)).count();
        self.on.fuel().draw(plain as u64)?;
        if first + position(plain) < end {
            return self.loose(|reader| reader.value(Mode::Plain, LiteralUse::Other));
        }
        while self.on.place() < end {
            if self.on.kind() == TokenKind::Number {
                self.literal(LiteralUse::Other)?;
            } else {
                self.on.step()?;
            }
        }
        Ok(())
    }

    /// The types between `()`. The name of a lone one is handed out.
    fn type_list(&mut self) -> Done<Option<u32>> {
        if !self.on.is_operator(Operator::ParenOpen) {
            self.unexpected();
            return Ok(None);
        }
        let Some(end) = self.open_group()? else {
            return Ok(None);
        };
        let (mut name, mut has_comma) = (None, false);
        while self.on.place() < end {
            self.attributes()?;
            // A pointer to a function can name its parameters.
            if self.on.kind() == TokenKind::Name && self.operator_ahead(1) == Some(Operator::Colon)
            {
                self.on.step()?;
                self.on.step()?;
            }
            // `...` takes the rest, and `(..)` stands for any parameters.
            if !self.on.eat_operator(Operator::Ellipsis)?
                && !self.on.eat_operator(Operator::Range)?
            {
                name = self.any_type(Bounds::Allowed)?;
            }
            if self.on.place() < end {
                self.next_in_list(end)?;
                has_comma = true;
            }
        }
        self.close_group(end)?;
        Ok(name.filter(|_| !has_comma))
    }

    fn type_result(&mut self) -> Done {
        if self.on.eat_operator(Operator::ThinArrow)? {
            self.needed_type(Bounds::Refused)?;
        }
        Ok(())
    }

    /// A path with types at any name: `a::B<C>::D` or `Fn(A) -> B`. The result is its last name.
    fn type_path(&mut self) -> Done<Option<u32>> {
        let before = self.names.len();
        let name = self.type_names(before);
        self.names.truncate(before);
        name
    }

    fn type_names(&mut self, before: usize) -> Done<Option<u32>> {
        let mut name = None;
        if self.is_angle_open() {
            self.generics()?;
        }
        loop {
            self.on.eat_operator(Operator::PathSeparator)?;
            if self.is_angle_open() {
                self.generics()?;
            } else if self.on.is_operator(Operator::ParenOpen) {
                self.type_list()?;
                self.type_result()?;
                return Ok(name);
            } else if self.is_path_name() || name.is_none() && self.is_word(words::UNDERSCORE) {
                let place = self.on.place();
                name = Some(place);
                self.names.push(place);
                self.on.step()?;
            } else {
                self.unexpected();
                return Ok(name);
            }
            if self.is_macro_here() {
                self.loose(|reader| reader.call_macro(before))?;
                return Ok(None);
            }
            let goes_on = self.on.is_operator(Operator::PathSeparator)
                || self.is_angle_open()
                || self.on.is_operator(Operator::ParenOpen);
            if !goes_on {
                return Ok(name);
            }
        }
    }

    fn is_angle_open(&self) -> bool {
        self.on.is_operator(Operator::Less) || self.on.is_operator(Operator::ShiftLeft)
    }

    /// Reads the list between `<` and `>` when it is here: types, lifetimes, values and their
    /// names, both where they are made and where they are given.
    pub(super) fn generics(&mut self) -> Done {
        if !self.is_angle_open() {
            return Ok(());
        }
        self.on.enter()?;
        let first = self.on.place();
        if self.on.is_operator(Operator::Less) || self.split_of() == 1 {
            self.on.step()?;
        } else {
            self.split = (first, 1);
        }
        while !self.closes_angle()? {
            let since = self.on.place();
            self.generic()?;
            if self.on.place() == since {
                // Without its `>` the list has no end that is known.
                self.gap_since(first);
                break;
            }
        }
        self.on.leave();
        Ok(())
    }

    /// One piece of such a list.
    fn generic(&mut self) -> Done {
        self.attributes()?;
        match self.on.ahead(0) {
            (TokenKind::Number | TokenKind::Text, _) => return self.literal(LiteralUse::Other),
            (TokenKind::Keyword, code) => {
                let is_value = matches!(
                    Keyword::from_code(code),
                    Some(Keyword::True | Keyword::False | Keyword::As)
                );
                if is_value {
                    return self.on.step();
                }
            }
            (TokenKind::Operator, code) => match Operator::from_code(code) {
                Some(Operator::Comma | Operator::Colon | Operator::Minus | Operator::Plus) => {
                    return self.on.step();
                }
                Some(Operator::BraceOpen) => {
                    return self.loose(|reader| reader.block(None));
                }
                _ => {
                    if self.eat_equal()? {
                        return Ok(());
                    }
                }
            },
            _ => {}
        }
        self.any_type(Bounds::Allowed)?;
        Ok(())
    }

    /// Moves over one `>`, also when it is the start of `>>`, `>=` or `>>=`.
    fn closes_angle(&mut self) -> Done<bool> {
        let used = self.split_of();
        let closes = match self.on.operator() {
            Some(Operator::Greater | Operator::GreaterOrEqual) => 1,
            Some(Operator::ShiftRight | Operator::ShiftRightEqual) => 2,
            _ => 0,
        };
        if used >= closes {
            return Ok(false);
        }
        self.split = (self.on.place(), used + 1);
        let is_whole =
            self.on.is_operator(Operator::Greater) || self.on.is_operator(Operator::ShiftRight);
        if is_whole && used + 1 == closes {
            self.on.step()?;
        }
        Ok(true)
    }

    /// How many characters of the token here were read already.
    pub(super) fn split_of(&self) -> u8 {
        if self.split.0 == self.on.place() {
            self.split.1
        } else {
            0
        }
    }

    /// Moves over `=`, also when it is what is left of `>=` or `>>=`.
    pub(super) fn eat_equal(&mut self) -> Done<bool> {
        let is_here = match self.on.operator() {
            Some(Operator::Equal) => true,
            Some(Operator::GreaterOrEqual) => self.split_of() == 1,
            Some(Operator::ShiftRightEqual) => self.split_of() == 2,
            _ => false,
        };
        if is_here {
            self.on.step()?;
        }
        Ok(is_here)
    }

    /// `where A: B, for<'a> C: D<'a>`.
    pub(super) fn where_clause(&mut self) -> Done {
        if !self.on.eat_keyword(Keyword::Where)? {
            return Ok(());
        }
        loop {
            let since = self.on.place();
            self.attributes()?;
            self.any_type(Bounds::Allowed)?;
            if self.on.eat_operator(Operator::Colon)? {
                self.any_type(Bounds::Allowed)?;
            }
            if !self.on.eat_operator(Operator::Comma)? || self.on.place() == since {
                return Ok(());
            }
        }
    }
}
