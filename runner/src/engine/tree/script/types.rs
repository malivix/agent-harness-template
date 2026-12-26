//! Types. A type leaves no node, so only its end matters, and [`Look`] finds it.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ImportKind, ImportMark, Keyword, LiteralUse, NameMark, NameReach, Operator, TokenKind,
    TokenSpan,
};
use super::word::Word;
use super::{Pair, Script, keyword_of, operator_of, operator_token};

/// What earlier looks found.
#[derive(Debug, Default)]
pub(super) struct TypeLooks {
    /// The last type that was looked at: its first token and the one behind it. An arrow
    /// function looks at its result type first and then reads it.
    last: Option<(u32, u32)>,
    /// Each `<` that starts no list of types, the first one last. In `a < b < c < d` one look
    /// fails for all of them, so none is looked at again.
    comparisons: Vec<u32>,
    /// Where the last type or list of types ended that the reader passed. A `>=` there closes it.
    passed: Option<u32>,
    /// The end of the last type, when it is a `>=` whose `>` belongs to the type.
    joined: Option<u32>,
}

impl Script<'_> {
    /// The token behind the type at `first`. `None` when no type stands there.
    pub(super) fn type_end(&mut self, first: u32) -> Result<Option<u32>, Reason> {
        if let Some((start, end)) = self.looks.last
            && start == first
        {
            return Ok(Some(end));
        }
        let mut look = Look::new(self, first);
        let is_type = look.whole()?;
        let end = look.at;
        self.looks.comparisons.clear();
        if !is_type {
            return Ok(None);
        }
        self.looks.last = Some((first, end));
        Ok(Some(end))
    }

    /// The token behind the list of types that the `<` at `first` starts. `None` when that is a
    /// comparison.
    pub(super) fn arguments_end(&mut self, first: u32) -> Result<Option<u32>, Reason> {
        while self
            .looks
            .comparisons
            .last()
            .is_some_and(|&last| last < first)
        {
            self.looks.comparisons.pop();
        }
        if self.looks.comparisons.last() == Some(&first) {
            return Ok(None);
        }
        self.looks.comparisons.clear();
        let mut look = Look::new(self, first);
        let is_list = look.arguments()? && look.pending == 0;
        let end = look.at;
        if !is_list {
            return Ok(None);
        }
        self.looks.comparisons.clear();
        Ok(Some(end))
    }

    /// Moves over a type. `None` and a gap when none is here.
    pub(super) fn type_span(&mut self) -> Result<Option<TokenSpan>, Reason> {
        let first = self.reader.place();
        let Some(end) = self.type_end(first)? else {
            self.unknown_here();
            return Ok(None);
        };
        self.pass_type(end)?;
        let last = self.type_last().max(first);
        Ok(Some(TokenSpan { first, last }))
    }

    /// The last token of the type that ends here. A `>=` counts with its `>`, and
    /// [`Texts::written`](crate::engine::names::Texts::written) leaves out the `=`.
    pub(super) fn type_last(&self) -> u32 {
        let here = self.reader.place();
        if self.looks.joined == Some(here) {
            here
        } else {
            self.reader.last()
        }
    }

    /// Moves over `: T` when it is here.
    pub(super) fn annotation(&mut self) -> Result<Option<TokenSpan>, Reason> {
        if self.reader.eat_operator(Operator::Colon)? {
            return self.type_span();
        }
        Ok(None)
    }

    /// Moves over `=`. In `let a: B<C>= 1` the lexer joined it with the end of the type.
    pub(super) fn eat_equal(&mut self) -> Result<bool, Reason> {
        let place = self.reader.place();
        let is_here = self.reader.is_operator(Operator::Equal)
            || (self.looks.passed == Some(place) && self.closes_types_with_equal(place));
        if is_here {
            self.reader.step()?;
        }
        Ok(is_here)
    }

    /// Moves over `=>`. In `(): A<B>=> c` the lexer joined a part of it with the end of the type.
    pub(super) fn eat_arrow(&mut self) -> Result<bool, Reason> {
        let place = self.reader.place();
        if self.is_at(place, Operator::FatArrow) {
            self.reader.step()?;
            return Ok(true);
        }
        let is_here = self.looks.passed == Some(place) && self.arrow_end(place) != place;
        if is_here {
            self.reader.step()?;
            self.reader.step()?;
        }
        Ok(is_here)
    }

    /// The token behind the `=>` at `token`, where a type ends. `token` itself when none is there.
    pub(super) fn arrow_end(&self, token: u32) -> u32 {
        if self.is_at(token, Operator::FatArrow) {
            token + 1
        } else if self.closes_types_with_equal(token) && self.is_at(token + 1, Operator::Greater) {
            token + 2
        } else {
            token
        }
    }

    fn closes_types_with_equal(&self, token: u32) -> bool {
        self.is_at(token, Operator::GreaterOrEqual)
            || self.is_at(token, Operator::ShiftRightEqual)
            || self.is_at(token, Operator::ShiftRightZeroEqual)
    }

    /// Moves over the types `<T, U>` when they are here.
    pub(super) fn type_list(&mut self) -> Result<(), Reason> {
        self.angles(None)
    }

    /// Moves over `<T extends A, U = B>` when it is here, a list that makes names. They
    /// stand in `Tree::names` from the result on.
    pub(super) fn type_parameters(&mut self, reach: NameReach) -> Result<usize, Reason> {
        let start = self.reader.tree().names.len();
        self.angles(Some(reach))?;
        Ok(start)
    }

    fn angles(&mut self, reach: Option<NameReach>) -> Result<(), Reason> {
        if !self.reader.is_operator(Operator::Less) {
            return Ok(());
        }
        if let Some(end) = self.arguments_end(self.reader.place())? {
            return self.pass(end, reach);
        }
        self.unknown_here();
        self.reader.step()
    }

    /// Moves to `end` over tokens that belong to types. Literals and `import("x")` count there.
    pub(super) fn pass_type(&mut self, end: u32) -> Result<(), Reason> {
        self.pass(end, None)
    }

    /// The same. With a `reach` the `<` here opens a list that makes names.
    fn pass(&mut self, end: u32, reach: Option<NameReach>) -> Result<(), Reason> {
        // For each open bracket how far the names reach that its list makes, if it makes some.
        let mut open: Vec<Option<NameReach>> = Vec::new();
        // The next name is the first one of its part of the list.
        let mut is_first = false;
        let mut makes = reach;
        while self.reader.place() < end && !self.reader.at_end() {
            if self.reader.is_keyword(Keyword::Import) {
                self.imported_type()?;
                continue;
            }
            if self.is_literal() {
                self.mark_literal(LiteralUse::Other);
            }
            match self.reader.operator() {
                Some(Operator::Less) => {
                    let made = makes.take().or_else(|| self.starts_function_type());
                    is_first = made.is_some();
                    open.push(made);
                }
                // `A<<T>(a: T) => T>`.
                Some(Operator::ShiftLeft) => {
                    is_first = true;
                    open.extend([None, Some(NameReach::Function)]);
                }
                Some(Operator::Greater | Operator::GreaterOrEqual) => drop(open.pop()),
                Some(Operator::ShiftRight | Operator::ShiftRightEqual) => {
                    open.truncate(open.len().saturating_sub(2));
                }
                Some(Operator::ShiftRightZero | Operator::ShiftRightZeroEqual) => {
                    open.truncate(open.len().saturating_sub(3));
                }
                Some(Operator::Comma) => is_first = matches!(open.last(), Some(Some(_))),
                Some(operator) if operator.is_closing() => drop(open.pop()),
                Some(operator) if operator.closed_by().is_some() => open.push(None),
                Some(_) => {}
                None => self.type_name(&mut is_first, open.last().copied().flatten()),
            }
            self.reader.step()?;
        }
        self.looks.passed = Some(end);
        self.looks.joined = (!open.is_empty() && self.closes_types_with_equal(end)).then_some(end);
        Ok(())
    }

    /// Marks the name here when it is a new one: the first of a part of a list, `infer T`, or
    /// `[K in A]`.
    fn type_name(&mut self, is_first: &mut bool, list: Option<NameReach>) {
        if self.reader.kind() != TokenKind::Name {
            // `const T` and `in T`.
            return;
        }
        let token = self.reader.place();
        let next = self.reader.ahead(1);
        let is_word = self.is_word(Word::Out) && next.0 == TokenKind::Name;
        let before = token.checked_sub(1).map(|before| self.token(before));
        let is_inferred = before.and_then(Word::of) == Some(Word::Infer);
        let is_key = keyword_of(next) == Some(Keyword::In)
            && before == Some(operator_token(Operator::BracketOpen));
        let reach = match list {
            Some(reach) if *is_first && !is_word => reach,
            _ if is_inferred || is_key => NameReach::Function,
            _ => return,
        };
        *is_first = false;
        self.reader.tree().names.push(NameMark { token, reach });
    }

    /// The `<` here stands where a type starts, as in `a: <T>(b: T) => T`. Behind a name it opens
    /// a list of types for that name.
    fn starts_function_type(&self) -> Option<NameReach> {
        let before = self.reader.place().checked_sub(1)?;
        let before = self.token(before);
        let ends_name = matches!(before.0, TokenKind::Name | TokenKind::Text)
            || keyword_of(before).is_some_and(|word| word != Keyword::New)
            || operator_of(before).is_some_and(Operator::is_closing);
        (!ends_name).then_some(NameReach::Function)
    }

    /// A number, a text or a template starts here. A text up to the next hole is only a part.
    fn is_literal(&self) -> bool {
        match self.reader.ahead(0) {
            (TokenKind::Number | TokenKind::TemplateStart, _) => true,
            (TokenKind::Text, _) => self.reader.text(self.reader.place()).last() != Some(&b'$'),
            _ => false,
        }
    }

    /// `import("x").T`.
    fn imported_type(&mut self) -> Result<(), Reason> {
        let token = self.reader.place();
        if self.is_operator_ahead(1, Operator::ParenOpen)
            && self.reader.ahead(2).0 == TokenKind::Text
        {
            let path = self.path_at(token + 2);
            let owner = self.scope.owner;
            self.reader.tree().imports.push(ImportMark {
                owner,
                ..ImportMark::new(token, path, ImportKind::TypeOnly)
            });
            // The path is no literal of the code.
            self.reader.step()?;
            self.reader.step()?;
        }
        self.reader.step()
    }
}

/// Finds the end of a type without moving the reader. A function gives false when no type stands
/// where one must.
struct Look<'s, 'a> {
    script: &'s mut Script<'a>,
    at: u32,
    /// The lexer joins `>>`. This many lists still end with the token at `at`.
    pending: u8,
}

impl<'s, 'a> Look<'s, 'a> {
    fn new(script: &'s mut Script<'a>, at: u32) -> Self {
        Self {
            script,
            at,
            pending: 0,
        }
    }

    fn token(&self) -> (TokenKind, u32) {
        self.script.token(self.at)
    }

    fn is(&self, operator: Operator) -> bool {
        self.token() == operator_token(operator)
    }

    fn keyword(&self) -> Option<Keyword> {
        keyword_of(self.token())
    }

    fn is_after_break(&self) -> bool {
        self.script.is_broken(self.at)
    }

    fn step(&mut self) -> Result<(), Reason> {
        self.at += 1;
        self.script.reader.fuel().draw(1)
    }

    fn eat(&mut self, operator: Operator) -> Result<bool, Reason> {
        let is_here = self.is(operator);
        if is_here {
            self.step()?;
        }
        Ok(is_here)
    }

    /// Moves behind the partner of the bracket here. False without one.
    fn group(&mut self) -> Result<bool, Reason> {
        let Some(mate) = self.script.mate_of(self.at) else {
            return Ok(false);
        };
        self.at = mate;
        self.step()?;
        Ok(true)
    }

    /// A type with its conditions: `A extends B ? C : D`.
    fn whole(&mut self) -> Result<bool, Reason> {
        // `[a < b, a < b, ...]` looks like lists inside of lists.
        if self.script.reader.is_deepest() {
            return Ok(false);
        }
        self.script.reader.enter()?;
        let is_type = self.conditional()?;
        self.script.reader.leave();
        Ok(is_type)
    }

    /// The false branch of a condition can be the next condition, so this is a loop.
    fn conditional(&mut self) -> Result<bool, Reason> {
        loop {
            if !self.union()? {
                return Ok(false);
            }
            // The second one is the bound in `A extends infer B extends C ? D : E`.
            let mut has_bound = false;
            while self.pending == 0
                && self.keyword() == Some(Keyword::Extends)
                && !self.is_after_break()
            {
                has_bound = true;
                self.step()?;
                if !self.union()? {
                    return Ok(false);
                }
            }
            if !has_bound || self.pending > 0 || !self.is(Operator::Question) {
                return Ok(true);
            }
            self.step()?;
            if !self.whole()? || self.pending > 0 || !self.eat(Operator::Colon)? {
                return Ok(false);
            }
        }
    }

    /// `A | B & C`, also with a sign at the start.
    fn union(&mut self) -> Result<bool, Reason> {
        if self.is(Operator::BitOr) || self.is(Operator::BitAnd) {
            self.step()?;
        }
        loop {
            if !self.part()? {
                return Ok(false);
            }
            let goes_on =
                self.pending == 0 && (self.is(Operator::BitOr) || self.is(Operator::BitAnd));
            if !goes_on {
                return Ok(true);
            }
            self.step()?;
        }
    }

    fn part(&mut self) -> Result<bool, Reason> {
        while self.is_prefix() {
            self.step()?;
        }
        let pair = self.token();
        if let Some(operator) = operator_of(pair) {
            return self.bracketed(operator);
        }
        match (pair.0, keyword_of(pair)) {
            (TokenKind::Name | TokenKind::Number | TokenKind::Text, _)
            | (
                _,
                Some(
                    Keyword::This | Keyword::Null | Keyword::Void | Keyword::True | Keyword::False,
                ),
            ) => self.step()?,
            (TokenKind::TemplateStart, _) => return Ok(self.group()? && self.suffixes()?),
            (_, Some(Keyword::Import)) => {
                self.step()?;
                if !self.is(Operator::ParenOpen) || !self.group()? {
                    return Ok(false);
                }
            }
            _ => return Ok(false),
        }
        self.suffixes()
    }

    /// `{ ... }`, `[A]`, `(A)`, `(a: A) => B`, `<T>(a: T) => B` and `-1`.
    fn bracketed(&mut self, first: Operator) -> Result<bool, Reason> {
        if first == Operator::Less {
            return Ok(self.arguments()? && self.pending == 0 && self.signature()?);
        }
        if first == Operator::Minus {
            self.step()?;
            let is_number = self.token().0 == TokenKind::Number;
            self.step()?;
            return Ok(is_number);
        }
        let is_open = matches!(
            first,
            Operator::BraceOpen | Operator::BracketOpen | Operator::ParenOpen
        );
        let is_function = first == Operator::ParenOpen && self.has_parameters();
        if !is_open || !self.group()? {
            return Ok(false);
        }
        if is_function && self.eat(Operator::FatArrow)? {
            return self.whole();
        }
        self.suffixes()
    }

    /// `(a: A) => B`.
    fn signature(&mut self) -> Result<bool, Reason> {
        Ok(self.is(Operator::ParenOpen)
            && self.group()?
            && self.eat(Operator::FatArrow)?
            && self.whole()?)
    }

    /// `.B`, `<C>`, `[D]` and `is E` behind a type.
    fn suffixes(&mut self) -> Result<bool, Reason> {
        while self.pending == 0 {
            if self.eat(Operator::Dot)? {
                if !matches!(self.token().0, TokenKind::Name | TokenKind::Keyword) {
                    return Ok(false);
                }
                self.step()?;
            } else if self.is_after_break() {
                break;
            } else if self.is(Operator::Less) || self.is(Operator::ShiftLeft) {
                if !self.arguments()? {
                    return Ok(false);
                }
            } else if self.is(Operator::BracketOpen) {
                if !self.group()? {
                    return Ok(false);
                }
            } else if Word::of(self.token()) == Some(Word::Is) {
                self.step()?;
                return self.whole();
            } else {
                break;
            }
        }
        Ok(true)
    }

    /// A word that stands before a type and changes it, such as `keyof`.
    fn is_prefix(&self) -> bool {
        if let Some(word) = self.keyword() {
            return matches!(word, Keyword::Typeof | Keyword::New);
        }
        let next = self.script.token(self.at + 1);
        match Word::of(self.token()) {
            Some(Word::Keyof | Word::Unique | Word::Readonly | Word::Infer) => starts_type(next),
            Some(Word::Asserts) => {
                matches!(next.0, TokenKind::Name | TokenKind::Keyword) && starts_type(next)
            }
            Some(Word::Abstract) => keyword_of(next) == Some(Keyword::New),
            _ => self.is(Operator::Ellipsis),
        }
    }

    /// The `(` here starts the parameters of a function type and no type in brackets.
    fn has_parameters(&self) -> bool {
        let first = self.at + 1;
        let is = |token, operator| self.script.is_at(token, operator);
        if is(first, Operator::ParenClose) || is(first, Operator::Ellipsis) {
            return true;
        }
        let kind = self.script.token(first).0;
        let is_pattern = is(first, Operator::BraceOpen) || is(first, Operator::BracketOpen);
        let last = match self.script.mate_of(first) {
            Some(mate) if is_pattern => mate,
            _ if matches!(kind, TokenKind::Name | TokenKind::Keyword) => first,
            _ => return false,
        };
        let after = last + 1;
        is(after, Operator::Colon)
            || is(after, Operator::Comma)
            || is(after, Operator::Question)
            || is(after, Operator::Equal)
            || (is(after, Operator::ParenClose) && is(after + 1, Operator::FatArrow))
    }

    /// `<A, B>`, also as parameters: `<const T extends U = V>`. It stands at the `<`.
    fn arguments(&mut self) -> Result<bool, Reason> {
        let first = self.at;
        let is_joined = self.is(Operator::ShiftLeft);
        self.step()?;
        let is_list = if is_joined {
            // `A<<T>(x: T) => T, B>`.
            self.argument_list()? && self.pending == 0 && self.signature()? && self.more()?
        } else {
            self.argument_list()?
        };
        if !is_list {
            self.script.looks.comparisons.push(first);
        }
        Ok(is_list)
    }

    /// The types of a list and its end.
    fn argument_list(&mut self) -> Result<bool, Reason> {
        loop {
            while self.is_variance() {
                self.step()?;
            }
            // `<>` and `<T,>`.
            if !self.is(Operator::Greater) && !self.whole()? {
                return Ok(false);
            }
            if self.pending == 0 && self.eat(Operator::Equal)? && !self.whole()? {
                return Ok(false);
            }
            if self.pending > 0 || !self.eat(Operator::Comma)? {
                return self.list_end();
            }
        }
    }

    /// What follows the first type of a list.
    fn more(&mut self) -> Result<bool, Reason> {
        if self.pending == 0 && self.eat(Operator::Comma)? {
            return self.argument_list();
        }
        self.list_end()
    }

    fn list_end(&mut self) -> Result<bool, Reason> {
        if self.pending > 0 {
            self.pending -= 1;
            if self.pending == 0 && !self.ends_with_equal() {
                self.step()?;
            }
            return Ok(true);
        }
        match operator_of(self.token()) {
            Some(Operator::Greater) => self.step()?,
            // The `=` belongs to what follows the type. See `Script::eat_equal`.
            Some(Operator::GreaterOrEqual) => {}
            Some(Operator::ShiftRight | Operator::ShiftRightEqual) => self.pending = 1,
            Some(Operator::ShiftRightZero | Operator::ShiftRightZeroEqual) => self.pending = 2,
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn ends_with_equal(&self) -> bool {
        self.is(Operator::ShiftRightEqual) || self.is(Operator::ShiftRightZeroEqual)
    }

    /// `const T`, `in T` and `out T` in a list of parameters.
    fn is_variance(&self) -> bool {
        matches!(self.keyword(), Some(Keyword::Const | Keyword::In))
            || (Word::of(self.token()) == Some(Word::Out)
                && self.script.token(self.at + 1).0 == TokenKind::Name)
    }
}

/// The token can be the first one of the type behind a word such as `keyof`.
fn starts_type(pair: Pair) -> bool {
    match (keyword_of(pair), operator_of(pair)) {
        (Some(word), _) => !matches!(word, Keyword::Extends | Keyword::In | Keyword::Instanceof),
        (None, Some(operator)) => matches!(
            operator,
            Operator::ParenOpen | Operator::BracketOpen | Operator::BraceOpen | Operator::Minus
        ),
        (None, None) => {
            matches!(
                pair.0,
                TokenKind::Name | TokenKind::Number | TokenKind::Text | TokenKind::TemplateStart
            ) && Word::of(pair) != Some(Word::Is)
        }
    }
}
