//! Declared names, and which of them other files see.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    FunctionFlags, ItemKind, ItemMark, Keyword, LiteralUse, Operator, TokenKind, TokenSpan,
    Visibility,
};
use super::scope::Place;
use super::{Script, keyword_of, operator_of, row};

/// The name that a variable, a property or a field gives to the function or class that is its
/// whole value.
#[derive(Clone, Copy, Debug)]
pub(super) struct Naming {
    /// The token of the name.
    pub(super) token: u32,
    /// The item of a variable, which then becomes that of the function.
    pub(super) item: Option<u32>,
    pub(super) visibility: Visibility,
    /// It belongs to an object that goes further than the function or literal around it.
    pub(super) is_member: bool,
}

impl Naming {
    pub(super) const fn new(token: u32, visibility: Visibility) -> Self {
        Self {
            token,
            item: None,
            visibility,
            is_member: false,
        }
    }

    /// The same place in the code gives the name at `token` instead.
    pub(super) const fn called(self, token: u32) -> Self {
        Self { token, ..self }
    }
}

/// What an expression has to know of its place.
#[derive(Clone, Copy, Debug)]
pub(super) struct Context {
    pub(super) naming: Option<Naming>,
    /// What a literal is used for that is the whole expression.
    pub(super) usage: LiteralUse,
    pub(super) colon: Colon,
}

/// Whom a `:` behind the expression belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Colon {
    Free,
    /// The expression stands between `?` and `:`, so `(a): b => c` is no arrow function with a
    /// type.
    OfTernary,
}

impl Context {
    pub(super) const PLAIN: Self = Self::used(LiteralUse::Other);

    pub(super) const fn used(usage: LiteralUse) -> Self {
        Self {
            naming: None,
            usage,
            colon: Colon::Free,
        }
    }
}

impl Script<'_> {
    /// Writes an item that begins here. [`Script::end_item`] says where it ends.
    pub(super) fn item(&mut self, name: u32, kind: ItemKind, visibility: Visibility) -> u32 {
        let first = self.reader.place().min(name);
        let span = TokenSpan { first, last: name };
        let (is_local, owner) = (self.scope.place != Place::File, self.scope.owner);
        let items = &mut self.reader.tree().items;
        items.push(ItemMark {
            name,
            kind,
            visibility,
            signature: span,
            span,
            is_local,
            owner,
        });
        row(items.len() - 1)
    }

    /// The visibility of a declaration, which takes the `export` before it.
    pub(super) fn take_export(&mut self) -> Visibility {
        if std::mem::take(&mut self.is_exported) {
            Visibility::Public
        } else {
            Visibility::Private
        }
    }

    /// The part of the item that a user relies on ends before the next token.
    pub(super) fn end_signature(&mut self, item: u32) {
        let last = self.type_last();
        if let Some(item) = self.reader.tree().items.get_mut(item as usize) {
            item.signature.last = last.max(item.signature.first);
        }
    }

    pub(super) fn end_item(&mut self, item: u32) {
        let last = self.reader.last();
        if let Some(item) = self.reader.tree().items.get_mut(item as usize) {
            item.span.last = last.max(item.span.first);
        }
    }

    /// The names in `Tree::names` from `start` on hold up to the last token.
    pub(super) fn end_names(&mut self, start: usize) {
        let last = self.reader.last();
        self.reader.tree().end_names(start, last);
    }

    /// Marks what the value from `first` up to here hands out: every name in it that is no key, no
    /// field and in no function. For `module.exports = wrap(a, b)` nobody knows which one, so it
    /// is all of them. `named` is the variable that gets the same value.
    pub(super) fn hand_out(&mut self, first: u32, named: Option<Naming>) -> Result<(), Reason> {
        let last = self.reader.place();
        if let Some(named) = named {
            self.exported.push(self.token(named.token).1);
        }
        let mut place = first;
        while place < last {
            self.reader.fuel().draw(1)?;
            let mate = self.mate_of(place);
            let is_body = mate.is_some() && self.is_at(place, Operator::BraceOpen) && {
                let before = operator_of(self.token(place.saturating_sub(1)));
                matches!(before, Some(Operator::ParenClose | Operator::FatArrow))
            };
            let is_head = mate.is_some_and(|mate| self.starts_body(mate + 1));
            place = match self.token(place) {
                _ if is_body || is_head => mate.unwrap_or(place),
                pair if operator_of(pair) == Some(Operator::FatArrow)
                    && !self.is_at(place + 1, Operator::BraceOpen) =>
                {
                    self.skip_to(place + 1, last, |operator| {
                        operator == Operator::Comma || operator.is_closing()
                    })?
                }
                pair if keyword_of(pair) == Some(Keyword::Class) => {
                    let name = self.token(place + 1);
                    if name.0 == TokenKind::Name {
                        self.exported.push(name.1);
                    }
                    let is_open = |operator| operator == Operator::BraceOpen;
                    let body = self.skip_to(place + 1, last, is_open)?;
                    self.mate_of(body).unwrap_or(body)
                }
                (TokenKind::Name, name) => {
                    if self.is_handed_out(place) {
                        self.exported.push(name);
                    }
                    place
                }
                _ => place,
            } + 1;
        }
        Ok(())
    }

    fn starts_body(&self, token: u32) -> bool {
        self.is_at(token, Operator::FatArrow) || self.is_at(token, Operator::BraceOpen)
    }

    /// The first of these operators from `place` on, not inside of a bracket, or `last`.
    fn skip_to(
        &mut self,
        mut place: u32,
        last: u32,
        is_end: impl Fn(Operator) -> bool,
    ) -> Result<u32, Reason> {
        while place < last && !operator_of(self.token(place)).is_some_and(&is_end) {
            self.reader.fuel().draw(1)?;
            place = self.mate_of(place).unwrap_or(place) + 1;
        }
        Ok(place)
    }

    /// The name at `token` is a value. It is no field, key or method, and no parameter of `a => b`.
    fn is_handed_out(&self, token: u32) -> bool {
        let before = operator_of(self.token(token.saturating_sub(1)));
        let is_field = matches!(before, Some(Operator::Dot | Operator::OptionalDot));
        let is_member = matches!(before, Some(Operator::BraceOpen | Operator::Comma));
        let is_method = self
            .mate_of(token + 1)
            .is_some_and(|mate| self.is_at(mate + 1, Operator::BraceOpen));
        let is_key = is_member && (self.is_at(token + 1, Operator::Colon) || is_method);
        !is_field && !is_key && !self.is_at(token + 1, Operator::FatArrow)
    }

    /// At the end of the file: gives the names in `export { a }` to everybody, and marks the
    /// functions that other files can use.
    pub(super) fn publish(&mut self) -> Result<(), Reason> {
        self.exported.sort_unstable();
        let count = self.reader.tree().items.len() + self.reader.tree().functions.len();
        // Each item is one step, with a search in the list of exports.
        self.reader.fuel().draw(count as u64)?;
        let are_unclear = self.exports.are_unclear();
        let is_module = self.exports.is_module;
        let (kinds, values) = {
            let tokens = self.reader.tokens();
            (&tokens.kind, &tokens.value)
        };
        let tree = self.reader.tree();
        let mut is_public = Vec::with_capacity(tree.items.len());
        for item in &mut tree.items {
            let name = values.get(item.name as usize);
            let is_listed = name.is_some_and(|name| self.exported.binary_search(name).is_ok());
            if item.owner.is_none() && !item.is_local {
                // `declare module "a"` tells everybody what a package is. In a file that is itself
                // a module it only adds to one from elsewhere.
                let is_package =
                    !is_module && kinds.get(item.name as usize) == Some(&TokenKind::Text);
                if is_listed || is_package {
                    item.visibility = Visibility::Public;
                } else if are_unclear && item.visibility == Visibility::Private {
                    item.visibility = Visibility::Package;
                }
            }
            // The owner of an item comes before it.
            let owner = item.owner.and_then(|owner| is_public.get(owner as usize));
            let is_open = owner.copied().unwrap_or(true);
            is_public.push(is_open && !item.is_local && item.visibility == Visibility::Public);
        }
        for function in &mut tree.functions {
            if is_public.get(function.item as usize) == Some(&true) {
                function.flags = function.flags.with(FunctionFlags::PUBLIC);
            }
        }
        Ok(())
    }
}
