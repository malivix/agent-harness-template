//! Declared names, and which of them other files see.

use super::super::super::answer::Reason;
use super::super::super::facts::{
    FunctionFlags, ItemKind, ItemMark, LiteralUse, TokenSpan, Visibility,
};
use super::scope::Place;
use super::{Script, row};

/// The name that a variable, a property or a field gives to the function or class that is its
/// whole value.
#[derive(Clone, Copy, Debug)]
pub(super) struct Naming {
    /// The token of the name.
    pub(super) token: u32,
    /// The item of a variable, which then becomes that of the function.
    pub(super) item: Option<u32>,
    pub(super) visibility: Visibility,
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
        let last = self.reader.last();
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

    /// At the end of the file: gives the names in `export { a }` to everybody, and marks the
    /// functions that other files can use.
    pub(super) fn publish(&mut self) -> Result<(), Reason> {
        self.exported.sort_unstable();
        let count = self.reader.tree().items.len() + self.reader.tree().functions.len();
        // Each item is one step, with a search in the list of exports.
        self.reader.fuel().draw(count as u64)?;
        let values = &self.reader.tokens().value;
        let tree = self.reader.tree();
        let mut is_public = Vec::with_capacity(tree.items.len());
        for item in &mut tree.items {
            let name = values.get(item.name as usize);
            let is_listed = name.is_some_and(|name| self.exported.binary_search(name).is_ok());
            if item.owner.is_none() && !item.is_local && is_listed {
                item.visibility = Visibility::Public;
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
