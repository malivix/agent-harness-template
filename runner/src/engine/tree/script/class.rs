//! Classes and their members.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    FunctionFlags, ItemKind, Keyword, LiteralUse, MemberKind, MemberMark, NameReach, NodeKind,
    Operator, Rows, TokenKind, TokenSpan, TypeForm, TypeMark, Visibility,
};
use super::item::{Context, Naming};
use super::operand::Suffixes;
use super::scope::Place;
use super::word::Word;
use super::{Script, row, settle};

/// What the words before the name of a member said.
#[derive(Clone, Copy, Debug)]
struct Modifiers {
    visibility: Visibility,
    flags: FunctionFlags,
}

impl Script<'_> {
    /// A class from its first word on. `naming` counts when it has no name of its own.
    pub(super) fn class(&mut self, naming: Option<Naming>) -> Result<(), Reason> {
        let first = self.reader.place();
        self.reader.step()?;
        let naming = self.own_class_name(naming)?;
        let outer = self.scope;
        let item = naming.map(|naming| self.named_item(naming, ItemKind::Type));
        let base = self.members.len();
        let mark = item.map(|item| {
            if let Some(item) = self.reader.tree().items.get_mut(item as usize) {
                item.signature.first = first.min(item.name);
                item.span.first = first.min(item.name);
            }
            self.type_mark(item, TypeForm::Record)
        });
        let names = self.type_parameters(NameReach::Until(0))?;
        let bases = self.heritage()?;
        if let Some(item) = item {
            self.end_signature(item);
            self.scope.owner = Some(item);
        }
        self.class_body()?;
        self.end_names(names);
        self.scope = outer;
        if let Some(item) = item {
            self.end_item(item);
        }
        self.end_type(mark, base, bases);
        Ok(())
    }

    fn own_class_name(&mut self, naming: Option<Naming>) -> Result<Option<Naming>, Reason> {
        let own = self.own_name()?;
        Ok(match (own, naming) {
            // The name of `export default class` is the word `default`, which `own` replaces.
            (Some(own), Some(given)) => Some(Naming {
                visibility: if given.item.is_none() {
                    given.visibility
                } else {
                    own.visibility
                },
                ..own
            }),
            (own, given) => own.or(given),
        })
    }

    /// Starts the row of a type. The result is its position.
    pub(super) fn type_mark(&mut self, item: u32, form: TypeForm) -> usize {
        let types = &mut self.reader.tree().types;
        types.push(TypeMark {
            item,
            form,
            members: Rows::default(),
            bases: Rows::default(),
        });
        types.len() - 1
    }

    /// Ends it with the members that wait since `base`.
    pub(super) fn end_type(&mut self, mark: Option<usize>, base: usize, bases: Rows) {
        let Some(mark) = mark else {
            self.members.truncate(base);
            return;
        };
        let members = settle(&mut self.members, base, &mut self.reader.tree().members);
        if let Some(mark) = self.reader.tree().types.get_mut(mark) {
            mark.members = members;
            mark.bases = bases;
        }
    }

    /// `extends a.b(c)<T> implements D, E`.
    fn heritage(&mut self) -> Result<Rows, Reason> {
        let mut parent = None;
        if self.reader.eat_keyword(Keyword::Extends)? {
            let first = self.reader.place();
            let mut operand = self.value(Context::PLAIN, first)?;
            self.suffixes(&mut operand, Suffixes::All)?;
            self.segments.truncate(operand.base);
            self.type_list()?;
            let last = self.reader.last().max(first);
            parent = Some(TokenSpan { first, last });
        }
        // A class inside the first one has written its own bases by now.
        let start = row(self.reader.tree().bases.len());
        self.reader.tree().bases.extend(parent);
        if self.eat_word(Word::Implements)? {
            self.base_types()?;
        }
        let end = row(self.reader.tree().bases.len());
        Ok(Rows { start, end })
    }

    /// `A, B<C>` behind `implements`, or behind the `extends` of an interface.
    pub(super) fn base_types(&mut self) -> Result<(), Reason> {
        loop {
            let span = self.type_span()?;
            self.reader.tree().bases.extend(span);
            if !self.reader.eat_operator(Operator::Comma)? {
                return Ok(());
            }
        }
    }

    fn class_body(&mut self) -> Result<(), Reason> {
        if !self.reader.is_operator(Operator::BraceOpen) {
            self.unknown_here();
            return Ok(());
        }
        let Some(mate) = self.enter_group()? else {
            return Ok(());
        };
        while self.reader.place() < mate {
            let since = self.reader.place();
            self.class_member()?;
            self.reader.moved(since)?;
        }
        self.leave_group(mate)
    }

    fn class_member(&mut self) -> Result<(), Reason> {
        self.decorators()?;
        if self.reader.eat_operator(Operator::Semicolon)? {
            return Ok(());
        }
        if self.is_word(Word::Static) && self.is_operator_ahead(1, Operator::BraceOpen) {
            return self.static_block();
        }
        let modifiers = self.modifiers()?;
        self.reader.eat_operator(Operator::Star)?;
        if self.is_index_signature() {
            self.reader.skip_group()?;
            self.annotation()?;
            return self.end_statement();
        }
        let Some(name) = self.member_name()? else {
            return Ok(());
        };
        // `a?: B`, `a!: B` and `a?(): B`.
        if !self.reader.eat_operator(Operator::Question)? {
            self.reader.eat_operator(Operator::Not)?;
        }
        let visibility = if self.reader.text(name).starts_with(b"#") {
            Visibility::Private
        } else {
            modifiers.visibility
        };
        if self.starts_parameters() {
            if !self.member_function(name, modifiers.flags, visibility)? {
                self.end_statement()?;
            }
            return Ok(());
        }
        let written = self.annotation()?;
        self.members.push(MemberMark {
            name,
            written,
            kind: MemberKind::Field,
        });
        if self.eat_equal()? {
            self.expression(Self::property_context(name, visibility))?;
        }
        self.end_statement()
    }

    fn static_block(&mut self) -> Result<(), Reason> {
        self.reader.step()?;
        let outer = self.scope;
        self.scope.place = Place::Function;
        let node = self.reader.open(NodeKind::Block)?;
        self.block_inside()?;
        self.reader.close(node);
        self.scope = outer;
        Ok(())
    }

    fn modifiers(&mut self) -> Result<Modifiers, Reason> {
        let mut found = Modifiers {
            visibility: Visibility::Public,
            flags: FunctionFlags::default(),
        };
        while self.can_follow_modifier(1) {
            match self.word_ahead(0) {
                Some(Word::Private) => found.visibility = Visibility::Private,
                Some(Word::Protected) => found.visibility = Visibility::Package,
                Some(Word::Async) => found.flags = found.flags.with(FunctionFlags::ASYNC),
                Some(
                    Word::Public
                    | Word::Static
                    | Word::Readonly
                    | Word::Abstract
                    | Word::Override
                    | Word::Declare
                    | Word::Accessor
                    | Word::Get
                    | Word::Set,
                ) => {}
                _ => break,
            }
            self.reader.step()?;
        }
        Ok(found)
    }

    /// `[key: string]: T` stands for many names and is no member of its own.
    pub(super) fn is_index_signature(&self) -> bool {
        self.reader.is_operator(Operator::BracketOpen)
            && self.reader.ahead(1).0 == TokenKind::Name
            && self.is_operator_ahead(2, Operator::Colon)
    }

    /// `@a.b(c)`, any number of them.
    pub(super) fn decorators(&mut self) -> Result<(), Reason> {
        while self.reader.eat_operator(Operator::At)? {
            let first = self.reader.place();
            let mut operand = self.value(Context::used(LiteralUse::Other), first)?;
            self.suffixes(&mut operand, Suffixes::NoIndex)?;
            self.segments.truncate(operand.base);
        }
        Ok(())
    }
}
