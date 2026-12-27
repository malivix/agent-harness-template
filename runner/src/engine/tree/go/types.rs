//! Types.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    Keyword, LiteralUse, MemberKind, MemberMark, NameMark, NameReach, Operator, TokenKind,
    TokenSpan, Tokens,
};
use super::{Go, length};

impl Go<'_> {
    /// Moves over one type. A gap when there is none.
    ///
    /// A type before another one, such as `*T`, `[]T` and the results of a function, is a round of
    /// the loop. Only brackets go deeper.
    pub(super) fn any_type(&mut self) -> Result<(), Reason> {
        self.reader.enter()?;
        while self.type_prefix()? {}
        self.reader.leave();
        Ok(())
    }

    /// Reads up to where the next type starts. False when the type ended.
    fn type_prefix(&mut self) -> Result<bool, Reason> {
        match (self.reader.operator(), self.reader.keyword()) {
            (Some(Operator::Star | Operator::Channel), _) | (_, Some(Keyword::Chan)) => {
                self.reader.step()?;
                Ok(true)
            }
            (Some(Operator::BracketOpen), _) => {
                self.array_length()?;
                Ok(true)
            }
            (Some(Operator::ParenOpen), _) => {
                if let Some(end) = self.open_group()? {
                    self.any_type()?;
                    self.close_group(end)?;
                }
                Ok(false)
            }
            (_, Some(Keyword::Map)) => {
                self.reader.step()?;
                if let Some(end) = self.open_group()? {
                    self.any_type()?;
                    self.close_group(end)?;
                }
                Ok(true)
            }
            (_, Some(Keyword::Func)) => {
                self.reader.step()?;
                self.parameters_of_type()?;
                if self.reader.is_operator(Operator::ParenOpen) {
                    self.parameters_of_type()?;
                    return Ok(false);
                }
                Ok(self.starts_type())
            }
            (_, Some(Keyword::Struct)) => {
                self.struct_type(None)?;
                Ok(false)
            }
            (_, Some(Keyword::Interface)) => {
                self.interface_type(None)?;
                Ok(false)
            }
            _ => {
                self.named_type()?;
                Ok(false)
            }
        }
    }

    /// `T`, `p.T` or `p.T[int, string]`.
    fn named_type(&mut self) -> Result<(), Reason> {
        if self.expect_name()?.is_none() {
            return Ok(());
        }
        if self.reader.eat_operator(Operator::Dot)? {
            self.expect_name()?;
        }
        if !self.reader.is_operator(Operator::BracketOpen) {
            return Ok(());
        }
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.reader.place() < end {
            self.any_type()?;
            if !self.reader.eat_operator(Operator::Comma)? {
                break;
            }
        }
        self.close_group(end)
    }

    /// `[]`, `[...]` or `[n]`.
    fn array_length(&mut self) -> Result<(), Reason> {
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        if self.reader.place() < end && !self.reader.eat_operator(Operator::Ellipsis)? {
            let is_header = std::mem::take(&mut self.is_header);
            self.expression(LiteralUse::Other)?;
            self.is_header = is_header;
        }
        self.close_group(end)
    }

    /// True where a type starts.
    pub(super) fn starts_type(&self) -> bool {
        starts_type(self.reader.ahead(0))
    }

    /// True at the name in `a int`, and false at a type such as `a`, `a.b` and `a[int]`.
    pub(super) fn is_name_before_type(&self) -> bool {
        if self.reader.kind() != TokenKind::Name {
            return false;
        }
        let next = self.reader.ahead(1);
        if next != (TokenKind::Operator, Operator::BracketOpen.code()) {
            let ellipsis = (TokenKind::Operator, Operator::Ellipsis.code());
            return next == ellipsis || starts_type(next);
        }
        // `a [2]int` has a type behind the bracket, `a[int]` has not.
        let tokens = self.reader.tokens();
        let mate = tokens.mate.get(self.reader.place() as usize + 1);
        let behind = mate.and_then(|&mate| {
            let index = (mate as usize).checked_add(1)?;
            Some((*tokens.kind.get(index)?, *tokens.value.get(index)?))
        });
        behind.is_some_and(starts_type)
    }

    /// `[P any, Q ~int | string]`.
    pub(super) fn type_parameters(&mut self, reach: NameReach) -> Result<(), Reason> {
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.reader.place() < end {
            if let Some(token) = self.expect_name()? {
                self.reader.tree().names.push(NameMark { token, reach });
            }
            if self.reader.eat_operator(Operator::Comma)? {
                continue;
            }
            self.type_union()?;
            if !self.reader.eat_operator(Operator::Comma)? {
                break;
            }
        }
        self.close_group(end)
    }

    /// `~int | string`. True when it is one type and nothing else.
    fn type_union(&mut self) -> Result<bool, Reason> {
        let mut is_single = true;
        loop {
            is_single &= !self.reader.eat_operator(Operator::Tilde)?;
            self.any_type()?;
            if !self.reader.eat_operator(Operator::BitOr)? {
                return Ok(is_single);
            }
            is_single = false;
        }
    }

    /// Tells `type T[P any] int` from `type T [n]int`, as the parser of Go does.
    pub(super) fn declares_type_parameters(&mut self) -> Result<bool, Reason> {
        let is_open = self.reader.is_operator(Operator::BracketOpen);
        if !is_open || self.reader.ahead(1).0 != TokenKind::Name {
            return Ok(false);
        }
        let next = self.reader.ahead(2);
        let is = |operator: Operator| next == (TokenKind::Operator, operator.code());
        if !is(Operator::Star) && !is(Operator::ParenOpen) {
            return Ok(is(Operator::Comma) || is(Operator::Tilde) || starts_type(next));
        }
        // `[P *C]` is a product and `[P (C)]` a call, unless something in there can only be a part
        // of a list or of a type.
        self.holds_type(self.reader.place() + 2)
    }

    /// True when a comma, or something that can only be a type, follows in the bracket around.
    fn holds_type(&mut self, first: u32) -> Result<bool, Reason> {
        let tokens = self.reader.tokens();
        let mut place = first as usize;
        // The brackets that are open here. What stands in those of a call is no part of it.
        let mut depth = 0_u32;
        // True behind a value. A bracket there is a call or an element.
        let mut has_value = false;
        while let (Some(&kind), Some(&code)) = (tokens.kind.get(place), tokens.value.get(place)) {
            self.reader.fuel().draw(1)?;
            match (kind, Operator::from_code(code)) {
                (TokenKind::End, _) => return Ok(false),
                (TokenKind::Keyword, _) => return Ok(starts_type((kind, code))),
                (TokenKind::Operator, Some(Operator::Tilde)) => return Ok(true),
                (TokenKind::Operator, Some(Operator::Comma)) if depth == 0 => return Ok(true),
                // `[]int`, but not the element `a[1]`.
                (TokenKind::Operator, Some(Operator::BracketOpen)) if !has_value => {
                    return Ok(true);
                }
                (TokenKind::Operator, Some(Operator::ParenOpen)) if !has_value => depth += 1,
                (TokenKind::Operator, Some(operator)) if operator.is_closing() => {
                    let Some(outer) = depth.checked_sub(1) else {
                        return Ok(false);
                    };
                    depth = outer;
                    has_value = true;
                }
                (TokenKind::Operator, Some(operator)) if operator.closed_by().is_some() => {
                    let mate = tokens.mate[place];
                    if mate == Tokens::NONE {
                        return Ok(false);
                    }
                    place = mate as usize;
                    has_value = true;
                }
                _ => has_value = kind != TokenKind::Operator,
            }
            place += 1;
        }
        Ok(false)
    }

    /// `struct { a, b int; T }`. Its fields become members when it is
    /// the type of `item`.
    pub(super) fn struct_type(&mut self, item: Option<u32>) -> Result<(), Reason> {
        self.reader.step()?;
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.reader.place() < end {
            let since = self.reader.place();
            if self.is_separator() {
                self.reader.step()?;
                continue;
            }
            self.field(item)?;
            if self.reader.kind() == TokenKind::Text {
                self.literal()?;
            }
            self.end_statement()?;
            self.reader.moved(since)?;
        }
        self.close_group(end)
    }

    fn field(&mut self, item: Option<u32>) -> Result<(), Reason> {
        let first = self.reader.place();
        let comma = (TokenKind::Operator, Operator::Comma.code());
        let is_list = self.reader.kind() == TokenKind::Name && self.reader.ahead(1) == comma;
        if !is_list && !self.is_name_before_type() {
            self.any_type()?;
            let span = TokenSpan {
                first,
                last: self.reader.last(),
            };
            if item.is_some() && span.last >= first {
                // It hands on its methods, so it is a base too.
                let tree = self.reader.tree();
                tree.bases.push(span);
                tree.members.push(member(first, Some(span)));
            }
            return Ok(());
        }
        let start = length(&self.reader.tree().members);
        while let Some(name) = self.expect_name()? {
            if item.is_some() {
                self.reader.tree().members.push(member(name, None));
            }
            if !self.reader.eat_operator(Operator::Comma)? {
                break;
            }
        }
        let type_first = self.reader.place();
        self.any_type()?;
        let last = self.reader.last();
        let written = (last >= type_first).then_some(TokenSpan {
            first: type_first,
            last,
        });
        if item.is_some() {
            let members = self.reader.tree().members.iter_mut();
            for own in members.skip(start as usize) {
                own.written = written;
            }
        }
        Ok(())
    }

    /// `interface { M(); io.Reader; ~int | string }`. Its methods become functions when it is the
    /// type of `item`.
    pub(super) fn interface_type(&mut self, item: Option<u32>) -> Result<(), Reason> {
        self.reader.step()?;
        let Some(end) = self.open_group()? else {
            return Ok(());
        };
        while self.reader.place() < end {
            let since = self.reader.place();
            if self.is_separator() {
                self.reader.step()?;
                continue;
            }
            self.interface_part(item)?;
            self.end_statement()?;
            self.reader.moved(since)?;
        }
        self.close_group(end)
    }

    fn interface_part(&mut self, item: Option<u32>) -> Result<(), Reason> {
        let open = (TokenKind::Operator, Operator::ParenOpen.code());
        if self.reader.kind() == TokenKind::Name && self.reader.ahead(1) == open {
            if let Some(item) = item {
                return self.interface_method(item);
            }
            self.reader.step()?;
            self.parameters_of_type()?;
            if self.reader.is_operator(Operator::ParenOpen) {
                self.parameters_of_type()?;
            } else if self.starts_type() {
                self.any_type()?;
            }
            return Ok(());
        }
        let first = self.reader.place();
        let is_single = self.type_union()?;
        let last = self.reader.last();
        if is_single && item.is_some() && last >= first {
            self.reader.tree().bases.push(TokenSpan { first, last });
        }
        Ok(())
    }
}

fn starts_type(token: (TokenKind, u32)) -> bool {
    match token {
        (TokenKind::Name, _) => true,
        (TokenKind::Operator, code) => [
            Operator::Star,
            Operator::BracketOpen,
            Operator::ParenOpen,
            Operator::Channel,
        ]
        .iter()
        .any(|operator| operator.code() == code),
        (TokenKind::Keyword, code) => [
            Keyword::Func,
            Keyword::Map,
            Keyword::Struct,
            Keyword::Interface,
            Keyword::Chan,
        ]
        .iter()
        .any(|keyword| keyword.code() == code),
        _ => false,
    }
}

fn member(name: u32, written: Option<TokenSpan>) -> MemberMark {
    MemberMark {
        name,
        written,
        kind: MemberKind::Field,
    }
}
