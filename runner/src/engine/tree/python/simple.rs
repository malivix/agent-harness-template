//! Statements that hold no other statement.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    ImportKind, ItemKind, Keyword, LiteralUse, NameMark, NameReach, NodeKind, Operator, Rows,
    TokenKind, TokenSpan, Tokens, TypeForm, TypeMark,
};
use super::operators::{UPDATING, has};
use super::target::Target;
use super::{Python, TYPE};

/// Places that a rule may look at for free. See [`Fuel`](crate::engine::Fuel).
const FREE: u32 = 8;

impl Python<'_> {
    /// The statements of one line, with its end.
    pub(super) fn line(&mut self) -> Result<(), Reason> {
        loop {
            self.simple()?;
            self.end = self.reader.last();
            if !self.eat(Operator::Semicolon)? || self.is_at_line_end() {
                break;
            }
        }
        self.end_line()
    }

    /// `lazy import a` and `lazy from a import b`, since Python 3.15.
    fn is_lazy_import(&self) -> bool {
        self.reader.ahead(0) == super::LAZY
            && [Keyword::Import, Keyword::From]
                .iter()
                .any(|word| self.reader.ahead(1) == (TokenKind::Keyword, word.code()))
    }

    pub(super) fn is_at_line_end(&self) -> bool {
        matches!(self.reader.kind(), TokenKind::LineEnd | TokenKind::End)
    }

    /// Moves over the end of the line. What is left before it is a gap.
    pub(super) fn end_line(&mut self) -> Result<(), Reason> {
        let first = self.reader.place();
        while !matches!(
            self.reader.kind(),
            TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent | TokenKind::End
        ) {
            self.reader.skip_group()?;
        }
        if self.reader.place() > first {
            self.end = self.reader.last();
            self.gap(first, self.end);
        }
        if self.reader.kind() == TokenKind::LineEnd {
            self.reader.step()?;
        }
        Ok(())
    }

    fn simple(&mut self) -> Result<(), Reason> {
        if self.is_lazy_import() {
            // The other file loads when somebody asks for the name.
            self.reader.step()?;
            let outer = std::mem::replace(&mut self.context.imports, ImportKind::Late);
            if self.reader.is_keyword(Keyword::From) {
                self.import_from()?;
            } else {
                self.import()?;
            }
            self.context.imports = outer;
            return Ok(());
        }
        match self.reader.keyword() {
            Some(Keyword::Return) => {
                self.below(NodeKind::Return, |own| {
                    own.reader.step()?;
                    if own.is_at_line_end() || own.is(Operator::Semicolon) {
                        return Ok(());
                    }
                    own.values().map(drop)
                })?;
            }
            Some(Keyword::Raise) => {
                self.below(NodeKind::Throw, Self::raise)?;
            }
            Some(Keyword::Break) => {
                self.reader.leaf(NodeKind::Break)?;
                self.reader.step()?;
            }
            Some(Keyword::Continue) => {
                self.reader.leaf(NodeKind::Continue)?;
                self.reader.step()?;
            }
            Some(word) => {
                self.below(NodeKind::Statement, |own| own.other(word))?;
            }
            None if self.reader.ahead(0) == TYPE && self.reader.ahead(1).0 == TokenKind::Name => {
                self.below(NodeKind::Statement, Self::alias)?;
            }
            None => {
                self.below(NodeKind::Statement, Self::value_statement)?;
            }
        }
        Ok(())
    }

    fn raise(&mut self) -> Result<(), Reason> {
        self.reader.step()?;
        if self.is_at_expression() {
            self.expression()?;
            if self.reader.eat_keyword(Keyword::From)? {
                self.expression()?;
            }
        }
        Ok(())
    }

    fn other(&mut self, word: Keyword) -> Result<(), Reason> {
        match Some(word) {
            Some(Keyword::Pass) => self.reader.step(),
            Some(Keyword::Import) => self.import(),
            Some(Keyword::From) => self.import_from(),
            Some(Keyword::Del) => {
                self.reader.step()?;
                self.targets(Target::Delete)
            }
            Some(Keyword::Assert) => {
                self.reader.step()?;
                self.using(LiteralUse::Expected, Self::expression)?;
                if self.eat(Operator::Comma)? {
                    self.expression()?;
                }
                Ok(())
            }
            Some(Keyword::Global | Keyword::Nonlocal) => self.outer_names(),
            _ => self.value_statement(),
        }
    }

    /// `global a, b`: another scope has made these names, so a write here makes none.
    fn outer_names(&mut self) -> Result<(), Reason> {
        self.reader.step()?;
        while self.reader.kind() == TokenKind::Name {
            let name = self.reader.value();
            self.names.make(name);
            self.reader.step()?;
            if !self.eat(Operator::Comma)? {
                return Ok(());
            }
        }
        self.unknown();
        Ok(())
    }

    /// An expression, or one of the forms of an assignment.
    fn value_statement(&mut self) -> Result<(), Reason> {
        let (items, members) = (self.reader.tree().items.len(), self.members.len());
        let mut written = None;
        match self.assignment()? {
            None => return self.values().map(drop),
            Some(Operator::Equal) => self.set_targets()?,
            Some(Operator::Colon) => {
                written = Some(self.annotated()?);
            }
            Some(_) => {
                self.target(Target::Update)?;
                self.reader.step()?;
                self.values()?;
            }
        }
        let last = self.reader.last();
        for item in &mut self.reader.tree().items[items..] {
            item.span.last = last;
            if let Some(own) = written {
                item.signature.last = own.last;
            }
        }
        for member in &mut self.members[members..] {
            member.written = written;
        }
        Ok(())
    }

    /// `a = b, c = value`.
    fn set_targets(&mut self) -> Result<(), Reason> {
        loop {
            self.targets(Target::Set)?;
            if !self.eat(Operator::Equal)? {
                self.unknown();
                return Ok(());
            }
            if self.assignment()? != Some(Operator::Equal) {
                return self.values().map(drop);
            }
        }
    }

    /// `a: type = value`. The result is the type.
    fn annotated(&mut self) -> Result<TokenSpan, Reason> {
        // Without a value the name is declared but not written.
        let is_name = self.reader.kind() == TokenKind::Name && self.is_next(Operator::Colon);
        let name = self.reader.value();
        if is_name && !self.has_value() {
            self.declare(name);
            self.reader.step()?;
        } else {
            self.target(Target::Set)?;
        }
        if !self.eat(Operator::Colon)? {
            self.unknown();
        }
        let first = self.reader.place();
        self.expression()?;
        let last = self.reader.last().max(first);
        if self.eat(Operator::Equal)? {
            self.values()?;
        }
        Ok(TokenSpan { first, last })
    }

    /// The operator that makes this statement an assignment: `=`, one such as `+=`, or the colon
    /// before a type. It stands outside of brackets, so few tokens are looked at.
    fn assignment(&mut self) -> Result<Option<Operator>, Reason> {
        self.find_operator(self.reader.place(), |code| {
            code == Operator::Equal.code() || code == Operator::Colon.code() || has(UPDATING, code)
        })
    }

    /// True when `=` stands in what is left of this statement.
    fn has_value(&mut self) -> bool {
        let found = self.find_operator(self.reader.place(), |code| code == Operator::Equal.code());
        found.is_ok_and(|operator| operator.is_some())
    }

    /// The first fitting operator of this statement outside of brackets, before a `lambda`.
    fn find_operator(
        &mut self,
        from: u32,
        fits: impl Fn(u32) -> bool,
    ) -> Result<Option<Operator>, Reason> {
        let tokens = self.reader.tokens();
        let mut looks = 0;
        let mut place = from;
        let mut found = None;
        while let (Some(kind), Some(&code)) = (
            tokens.kind.get(place as usize),
            tokens.value.get(place as usize),
        ) {
            looks += 1;
            if *kind == TokenKind::Operator && fits(code) {
                found = Operator::from_code(code);
                break;
            }
            if ends_statement(*kind, code) {
                break;
            }
            let mate = self.mate_of(place);
            place = if mate != Tokens::NONE && mate > place {
                mate + 1
            } else {
                place + 1
            };
        }
        if looks > FREE {
            self.reader.fuel().draw(u64::from(looks))?;
        }
        Ok(found)
    }

    /// `type Name[T] = value`.
    fn alias(&mut self) -> Result<(), Reason> {
        let first = self.reader.place();
        self.reader.step()?;
        let item = self.add_item(first, ItemKind::Type);
        self.reader.tree().types.push(TypeMark {
            item,
            form: TypeForm::Alias,
            members: Rows::default(),
            bases: Rows::default(),
        });
        self.reader.step()?;
        let names = self.reader.tree().names.len();
        self.type_parameters(Some(NameReach::Until(0)))?;
        if self.eat(Operator::Equal)? {
            self.expression()?;
        } else {
            self.unknown();
        }
        let last = self.reader.last();
        if let Some(item) = self.reader.tree().items.get_mut(item as usize) {
            // Who uses the name relies on what it stands for.
            item.signature.last = last;
            item.span.last = last;
        }
        self.reader.tree().end_names(names, last);
        Ok(())
    }

    /// `[T: Bound = Default, *Ts, **P]` behind a name, if it is there. Those of a type have
    /// a `reach`. Those of a function do not leave its body.
    pub(super) fn type_parameters(&mut self, reach: Option<NameReach>) -> Result<(), Reason> {
        let Some(end) = self.reader.mate() else {
            return Ok(());
        };
        if !self.is(Operator::BracketOpen) {
            return Ok(());
        }
        self.reader.step()?;
        while self.reader.place() < end {
            if !self.eat(Operator::Star)? {
                self.eat(Operator::Power)?;
            }
            if self.reader.kind() != TokenKind::Name {
                break;
            }
            let token = self.reader.place();
            if let Some(reach) = reach {
                self.reader.tree().names.push(NameMark { token, reach });
            }
            self.write_name(Target::Inner)?;
            if self.eat(Operator::Colon)? {
                self.expression()?;
            }
            if self.eat(Operator::Equal)? {
                self.eat(Operator::Star)?;
                self.expression()?;
            }
            if !self.eat(Operator::Comma)? {
                break;
            }
        }
        self.leave_group(end)
    }
}

/// True where no operator of this statement can follow: at its end, or at a `lambda`, whose
/// colon is its own.
fn ends_statement(kind: TokenKind, code: u32) -> bool {
    matches!(
        kind,
        TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent | TokenKind::End
    ) || (kind == TokenKind::Operator && code == Operator::Semicolon.code())
        || (kind == TokenKind::Keyword && code == Keyword::Lambda.code())
}
