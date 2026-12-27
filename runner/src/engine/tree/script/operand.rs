//! Operands: a value with the signs before it and the dots, calls and indexes behind it.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    Access, FieldMark, FunctionFlags, Keyword, LiteralUse, NodeKind, Operator, TokenKind,
    TokenSpan, Visibility,
};
use super::function::Start;
use super::item::{Colon, Context, Naming};
use super::pattern::Target;
use super::word::Word;
use super::{Script, keyword_of, operator_of};

/// What an `=` behind an operand would write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Written {
    /// The variable with this token.
    Name(u32),
    /// The field in this row of `Tree::field_uses`.
    Field(u32),
    /// An element, or nothing that can be written.
    Other,
}

/// An operand, as far as it was read. Its names wait in `Script::segments` from `base` on.
#[derive(Clone, Copy, Debug)]
pub(super) struct Operand {
    /// Its first token, behind the signs.
    pub(super) first: u32,
    pub(super) base: usize,
    /// A part of it is no name. See `CallMark::callee`.
    pub(super) is_partial: bool,
    /// The last name, when nothing stands behind it.
    pub(super) name: Option<u32>,
    pub(super) written: Written,
    /// The call that it ends with, in `Tree::calls`.
    pub(super) call: Option<u32>,
    /// Nothing can follow in the same expression, as behind the body of an arrow function.
    pub(super) is_end: bool,
}

/// The suffixes that an operand can have here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Suffixes {
    All,
    /// In `new a.b()` the bracket belongs to `new`.
    NoCall,
    /// In `@a ["b"]() {}` the bracket is the name of the next member.
    NoIndex,
}

impl Operand {
    /// A value that is no chain of names.
    fn value(first: u32, base: usize) -> Self {
        Self {
            first,
            base,
            is_partial: true,
            name: None,
            written: Written::Other,
            call: None,
            is_end: false,
        }
    }
}

impl Script<'_> {
    pub(super) fn operand(&mut self, mut context: Context) -> Result<Operand, Reason> {
        let first = self.reader.place();
        let is_awaited = match self.signs(context)? {
            Signs::Value { is_awaited } => is_awaited,
            Signs::Update => {
                let mut operand = self.value(Context::PLAIN, first)?;
                self.suffixes(&mut operand, Suffixes::All)?;
                self.write(operand.written, Access::ReadWrite)?;
                operand.written = Written::Other;
                return Ok(self.not_alone(operand));
            }
            Signs::Nothing => {
                return Ok(Operand::value(first, self.segments.len()));
            }
        };
        let has_signs = self.reader.place() > first;
        if has_signs {
            context.naming = None;
        }
        let mut operand = self.value(context, first)?;
        if operand.is_end {
            return Ok(operand);
        }
        self.suffixes(&mut operand, Suffixes::All)?;
        if let (true, Some(call)) = (is_awaited, operand.call)
            && let Some(call) = self.reader.tree().calls.get_mut(call as usize)
        {
            call.is_awaited = true;
        }
        let mut is_cast = false;
        while matches!(self.word_ahead(0), Some(Word::As | Word::Satisfies)) && self.is_near(0) {
            is_cast = true;
            self.reader.step()?;
            if !self.reader.eat_keyword(Keyword::Const)? {
                self.type_span()?;
            }
        }
        if has_signs {
            // `await (!f())` waits for no call.
            operand.call = None;
        }
        Ok(if has_signs || is_cast {
            self.not_alone(operand)
        } else {
            operand
        })
    }

    /// The names of a chain with a sign or a cast do not reach through brackets around it.
    fn not_alone(&mut self, mut operand: Operand) -> Operand {
        self.segments.truncate(operand.base);
        operand.is_partial = true;
        operand.name = None;
        operand
    }

    /// Everything before the value itself: `!`, `typeof`, `await`, `<T>` and so on.
    fn signs(&mut self, context: Context) -> Result<Signs, Reason> {
        let mut is_awaited = false;
        loop {
            let was_awaited = std::mem::replace(&mut is_awaited, false);
            match (self.reader.operator(), self.reader.keyword()) {
                (
                    Some(
                        Operator::Not
                        | Operator::Minus
                        | Operator::Plus
                        | Operator::Tilde
                        | Operator::Ellipsis,
                    ),
                    _,
                )
                | (_, Some(Keyword::Typeof | Keyword::Void | Keyword::Delete)) => {
                    self.reader.step()?;
                }
                (Some(Operator::Increment | Operator::Decrement), _) => {
                    self.reader.step()?;
                    return Ok(Signs::Update);
                }
                (Some(Operator::At), _) => self.decorators()?,
                // `<T>value` or `<T>(a) => b`.
                (Some(Operator::Less), _)
                    if !self.is_arrow(self.reader.place(), context.colon)? =>
                {
                    self.type_list()?;
                }
                (_, Some(Keyword::Await)) => {
                    self.reader.leaf(NodeKind::Await)?;
                    self.reader.step()?;
                    is_awaited = true;
                }
                (_, Some(Keyword::Yield)) => {
                    self.reader.step()?;
                    let is_all = self.reader.eat_operator(Operator::Star)?;
                    if !is_all && (!self.is_near(0) || !self.starts_operand(0)) {
                        return Ok(Signs::Nothing);
                    }
                }
                _ => {
                    return Ok(Signs::Value {
                        is_awaited: was_awaited,
                    });
                }
            }
        }
    }

    /// True when the token `offset` places on can be the first one of an operand.
    pub(super) fn starts_operand(&self, offset: u32) -> bool {
        let pair = self.reader.ahead(offset);
        match pair.0 {
            TokenKind::Number | TokenKind::Text | TokenKind::TemplateStart | TokenKind::Name => {
                true
            }
            TokenKind::Keyword => {
                !matches!(keyword_of(pair), Some(Keyword::In | Keyword::Instanceof))
            }
            TokenKind::Operator => matches!(
                operator_of(pair),
                Some(
                    Operator::ParenOpen
                        | Operator::BracketOpen
                        | Operator::BraceOpen
                        | Operator::Less
                        | Operator::Not
                        | Operator::Minus
                        | Operator::Plus
                        | Operator::Tilde
                        | Operator::Increment
                        | Operator::Decrement
                        | Operator::At
                )
            ),
            TokenKind::LineEnd
            | TokenKind::Indent
            | TokenKind::Dedent
            | TokenKind::Lifetime
            | TokenKind::TemplateEnd
            | TokenKind::Markup
            | TokenKind::End => false,
        }
    }

    /// The value itself. `first` is where the operand began, with its signs.
    pub(super) fn value(&mut self, context: Context, first: u32) -> Result<Operand, Reason> {
        let place = self.reader.place();
        let mut operand = Operand::value(place, self.segments.len());
        match (self.reader.kind(), self.reader.operator()) {
            (TokenKind::Name, _) => return self.name_value(context, operand),
            (TokenKind::Keyword, _) => return self.keyword_value(context, operand),
            (TokenKind::Number | TokenKind::Text, _) => self.literal(first, context)?,
            (TokenKind::TemplateStart, _) => self.template()?,
            (_, Some(Operator::ParenOpen | Operator::Less)) => {
                if self.is_arrow(place, context.colon)? {
                    return self.arrow(context, operand);
                }
                return self.group(operand);
            }
            (_, Some(Operator::BracketOpen | Operator::BraceOpen)) => {
                self.collection(context.naming)?;
            }
            _ => self.no_value(&mut operand),
        }
        Ok(operand)
    }

    /// An array, an object, or a pattern that gets a value.
    fn collection(&mut self, naming: Option<Naming>) -> Result<(), Reason> {
        let mate = self.reader.mate();
        if mate.is_some_and(|mate| self.is_at(mate + 1, Operator::Equal)) {
            self.target(Target::WRITTEN)
        } else if self.reader.is_operator(Operator::BraceOpen) {
            self.object(naming)
        } else {
            self.array()
        }
    }

    fn no_value(&mut self, operand: &mut Operand) {
        self.unknown_here();
        operand.is_end = true;
    }

    fn name_value(&mut self, context: Context, operand: Operand) -> Result<Operand, Reason> {
        if self.is_operator_ahead(1, Operator::FatArrow) {
            return self.arrow(context, operand);
        }
        if self.is_word(Word::Async) && self.is_near(1) {
            if self.reader.ahead(1) == (TokenKind::Keyword, Keyword::Function.code()) {
                return self.function_value(context, operand);
            }
            let is_short = self.reader.ahead(1).0 == TokenKind::Name
                && self.is_operator_ahead(2, Operator::FatArrow);
            if is_short || self.is_arrow(operand.first + 1, context.colon)? {
                return self.arrow(context, operand);
            }
        }
        self.chain_start(operand)
    }

    /// A name, `this` or another word that starts a chain of names.
    fn chain_start(&mut self, mut operand: Operand) -> Result<Operand, Reason> {
        if self.reader.kind() == TokenKind::Name {
            operand.written = Written::Name(operand.first);
        }
        operand.is_partial = false;
        operand.name = Some(operand.first);
        self.segments.push(operand.first);
        self.reader.step()?;
        Ok(operand)
    }

    fn keyword_value(&mut self, context: Context, mut operand: Operand) -> Result<Operand, Reason> {
        match self.reader.keyword() {
            // `import.meta` is a value and no chain of names.
            Some(Keyword::Import) if self.is_operator_ahead(1, Operator::Dot) => {
                self.reader.step()?;
                self.reader.step()?;
                self.reader.step()?;
            }
            // `let` is a name in old scripts.
            Some(Keyword::This | Keyword::Super | Keyword::Let) => {
                return self.chain_start(operand);
            }
            Some(Keyword::Import) if self.is_operator_ahead(1, Operator::ParenOpen) => {
                return self.chain_start(operand);
            }
            Some(Keyword::Null | Keyword::True | Keyword::False) => self.reader.step()?,
            Some(Keyword::New) => operand.call = self.new_value()?,
            Some(Keyword::Function) => return self.function_value(context, operand),
            Some(Keyword::Class) => {
                let naming = self.value_naming(context)?;
                self.class(naming)?;
            }
            _ => self.no_value(&mut operand),
        }
        Ok(operand)
    }

    /// The name that the place gives to the `function` or `class` here.
    fn value_naming(&mut self, context: Context) -> Result<Option<Naming>, Reason> {
        if context.naming.is_none() || !self.is_whole()? {
            return Ok(None);
        }
        Ok(context.naming)
    }

    /// `( ... )`. The names of a single chain inside reach through the brackets.
    fn group(&mut self, mut operand: Operand) -> Result<Operand, Reason> {
        let Some(mate) = self.enter_group()? else {
            return Ok(operand);
        };
        let mut inner = self.operands(Context::PLAIN)?;
        while self.reader.eat_operator(Operator::Comma)? {
            self.expression(Context::PLAIN)?;
            inner = None;
        }
        self.leave_group(mate)?;
        match inner {
            Some(inner) if !inner.is_end => {
                operand.is_partial = inner.is_partial;
                operand.name = inner.name;
                operand.written = inner.written;
                operand.call = inner.call;
            }
            _ => self.segments.truncate(operand.base),
        }
        Ok(operand)
    }

    fn arrow(&mut self, context: Context, mut operand: Operand) -> Result<Operand, Reason> {
        let mut flags = FunctionFlags::VALUE;
        let is_async = self.is_word(Word::Async) && !self.is_operator_ahead(1, Operator::FatArrow);
        if is_async {
            flags = flags.with(FunctionFlags::ASYNC);
            self.reader.step()?;
        }
        self.function(Start {
            first: operand.first,
            naming: context.naming,
            flags,
            colon: context.colon,
        })?;
        operand.is_end = true;
        Ok(operand)
    }

    fn function_value(&mut self, context: Context, operand: Operand) -> Result<Operand, Reason> {
        let naming = self.value_naming(context)?;
        let mut flags = FunctionFlags::VALUE;
        if self.eat_word(Word::Async)? {
            flags = flags.with(FunctionFlags::ASYNC);
        }
        let first = self.reader.place();
        self.reader.step()?;
        self.reader.eat_operator(Operator::Star)?;
        let naming = self.own_name(naming)?;
        let has_body = self.function(Start {
            first,
            naming,
            flags,
            colon: Colon::Free,
        })?;
        if !has_body {
            self.unknown_here();
        }
        Ok(operand)
    }

    /// The name that a function or class writes itself, else the `given` one.
    pub(super) fn own_name(&mut self, given: Option<Naming>) -> Result<Option<Naming>, Reason> {
        // `class extends A` and `class implements A` have none.
        let is_name = self.reader.kind() == TokenKind::Name
            && !(self.is_word(Word::Implements) && self.reader.ahead(1).0 == TokenKind::Name);
        let is_word = self.reader.is_keyword(Keyword::Await)
            || self.reader.is_keyword(Keyword::Yield)
            || self.reader.is_keyword(Keyword::Let);
        if !is_name && !is_word {
            return Ok(given);
        }
        let token = self.reader.place();
        self.reader.step()?;
        // The name of `export default class` is the word `default`, which the own one replaces.
        // A variable keeps its item, and the own name holds only inside.
        let given = given.filter(|given| given.item.is_none());
        Ok(Some(given.map_or(
            Naming::new(token, Visibility::Private),
            |given| given.called(token),
        )))
    }

    pub(super) fn suffixes(
        &mut self,
        operand: &mut Operand,
        allowed: Suffixes,
    ) -> Result<(), Reason> {
        loop {
            match self.reader.ahead(0) {
                pair @ (TokenKind::Operator, _) => match operator_of(pair) {
                    Some(Operator::Dot | Operator::OptionalDot) => self.field(operand)?,
                    Some(Operator::ParenOpen) if allowed != Suffixes::NoCall => {
                        self.call(operand)?;
                    }
                    Some(Operator::BracketOpen) if allowed != Suffixes::NoIndex => {
                        self.index()?;
                        self.end_chain(operand);
                    }
                    Some(Operator::Not) if self.is_near(0) => self.reader.step()?,
                    // `f<<T>(x: T) => T>(y)`.
                    Some(Operator::Less | Operator::ShiftLeft) => {
                        if !self.type_arguments()? {
                            return Ok(());
                        }
                    }
                    Some(Operator::Increment | Operator::Decrement) if self.is_near(0) => {
                        self.write(operand.written, Access::ReadWrite)?;
                        self.end_chain(operand);
                        return self.reader.step();
                    }
                    _ => return Ok(()),
                },
                (TokenKind::Text | TokenKind::TemplateStart, _) if self.is_template() => {
                    self.tagged_template(operand)?;
                }
                _ => return Ok(()),
            }
        }
    }

    /// What comes next is no longer a name of the chain.
    pub(super) fn end_chain(&mut self, operand: &mut Operand) {
        self.segments.truncate(operand.base);
        operand.is_partial = true;
        operand.name = None;
        operand.written = Written::Other;
        operand.call = None;
    }

    /// `.name`, or the `?.` before a call or an index.
    fn field(&mut self, operand: &mut Operand) -> Result<(), Reason> {
        let last = self.reader.last();
        let is_optional = self.reader.is_operator(Operator::OptionalDot);
        self.reader.step()?;
        let field = self.reader.place();
        if !matches!(self.reader.kind(), TokenKind::Name | TokenKind::Keyword) {
            let goes_on = self.reader.is_operator(Operator::ParenOpen)
                || self.reader.is_operator(Operator::BracketOpen)
                || self.reader.is_operator(Operator::Less)
                || self.is_template();
            if !is_optional || !goes_on {
                self.unknown_here();
            }
            return Ok(());
        }
        let function = self.scope.function;
        let receiver = TokenSpan {
            first: operand.first,
            last,
        };
        let fields = &mut self.reader.tree().field_uses;
        // When a call follows, it takes this back.
        fields.push(FieldMark {
            function,
            receiver,
            field,
            access: Access::Read,
        });
        operand.written = Written::Field(super::row(fields.len() - 1));
        operand.name = Some(field);
        operand.call = None;
        self.segments.push(field);
        self.reader.step()
    }

    /// Moves over `<T>` in `f<T>(x)`. False when the `<` here compares.
    fn type_arguments(&mut self) -> Result<bool, Reason> {
        if !self.gives_types {
            return Ok(false);
        }
        let Some(end) = self.arguments_end(self.reader.place())? else {
            return Ok(false);
        };
        // The rule of the compiler: behind types cannot stand what starts a value, except for
        // a bracket or a template that takes them.
        let fits = match operator_of(self.token(end)) {
            Some(Operator::ParenOpen) => true,
            Some(
                Operator::Less
                | Operator::Greater
                | Operator::GreaterOrEqual
                | Operator::ShiftRightEqual
                | Operator::ShiftRightZeroEqual
                | Operator::Plus
                | Operator::Minus,
            ) => false,
            None if self.is_template_at(end) => true,
            _ => self.fits_behind_types(end),
        };
        if fits {
            self.pass_type(end)?;
        }
        Ok(fits)
    }

    fn fits_behind_types(&self, token: u32) -> bool {
        let offset = token.saturating_sub(self.reader.place());
        let is_cast = matches!(self.word_ahead(offset), Some(Word::As | Word::Satisfies));
        is_cast || !self.is_near(offset) || !self.starts_operand(offset)
    }

    /// The text here is in backticks.
    pub(super) fn is_template(&self) -> bool {
        self.is_template_at(self.reader.place())
    }

    fn is_template_at(&self, token: u32) -> bool {
        matches!(
            self.token(token).0,
            TokenKind::Text | TokenKind::TemplateStart
        ) && self.reader.text(token).first() == Some(&b'`')
    }

    /// A property with a function as its value gives it a name.
    pub(super) fn property_context(naming: Naming) -> Context {
        Context {
            naming: Some(naming),
            ..Context::used(LiteralUse::Built)
        }
    }
}

/// What stood before a value.
#[derive(Clone, Copy, Debug)]
enum Signs {
    Value {
        is_awaited: bool,
    },
    /// `++` or `--`.
    Update,
    /// A `yield` without a value.
    Nothing,
}
