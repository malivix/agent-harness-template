//! What a file hands out through the object of its exports, for those who `require` it.
//!
//! The object is followed through `exports`, `module.exports`, `this` outside of everything, and
//! the variables that are declared with one of them. Where it goes elsewhere, as in
//! `f(exports)`, nobody knows what gets into it. Then no name of the file counts as private.

use super::super::super::facts::{Keyword, Operator, TokenKind, Visibility};
use super::item::Naming;
use super::operand::{Operand, Written};
use super::scope::Place;
use super::word::Word;
use super::{Script, keyword_of, operator_of};

/// What the reader knows of the exports.
#[derive(Debug, Default)]
pub(super) struct Exports {
    /// The numbers of the variables that stand for the object.
    names: std::collections::BTreeSet<u32>,
    /// The object went where nobody follows it.
    has_escaped: bool,
    /// The file has an `import` or `export`, so it has no such object.
    pub(super) is_module: bool,
}

/// The targets of `a = b = c` up to here.
#[derive(Debug, Default)]
pub(super) struct Chain {
    /// The `=` behind the first export.
    pub(super) handed_out: Option<u32>,
    /// One of them is a variable that nobody follows.
    has_variable: bool,
}

impl Exports {
    /// Some other file can use a name that this one does not hand out in sight.
    pub(super) const fn are_unclear(&self) -> bool {
        self.has_escaped && !self.is_module
    }
}

impl Script<'_> {
    /// The token behind the object of exports that starts at `first`.
    fn exports_end(&self, first: u32) -> Option<u32> {
        let start = self.token(first);
        let is_here = match Word::of(start) {
            Some(Word::Exports) => true,
            Some(Word::Module) => {
                let is_field = self.is_dot(first + 1)
                    && Word::of(self.token(first + 2)) == Some(Word::Exports);
                let is_text = self.is_text_index(first + 1)
                    && matches!(
                        self.reader.text(first + 2),
                        b"'exports'" | b"\"exports\"" | b"`exports`"
                    );
                return if is_field {
                    Some(first + 3)
                } else {
                    is_text.then_some(first + 4)
                };
            }
            _ if keyword_of(start) == Some(Keyword::This) => {
                self.scope.place == Place::File && self.scope.owner.is_none()
            }
            _ => start.0 == TokenKind::Name && self.exports.names.contains(&start.1),
        };
        is_here.then_some(first + 1)
    }

    fn is_dot(&self, token: u32) -> bool {
        self.is_at(token, Operator::Dot) || self.is_at(token, Operator::OptionalDot)
    }

    /// `["a"]` starts at `token`.
    fn is_text_index(&self, token: u32) -> bool {
        self.is_at(token, Operator::BracketOpen)
            && self.token(token + 1).0 == TokenKind::Text
            && self.is_at(token + 2, Operator::BracketClose)
    }

    /// Notes that `target`, which ends here, gets a value. The result is the name that this gives to
    /// a function or class. Everybody can use an export. Of another member nobody knows who holds
    /// its object.
    pub(super) fn assigned(&mut self, target: &Operand, chain: &mut Chain) -> Option<Naming> {
        let end = self.exports_end(target.first);
        let is_module = Word::of(self.token(target.first)) == Some(Word::Module);
        // `exports = a` only gives the name `exports` to something else.
        let is_export = end.is_some_and(|end| is_module || end < self.reader.place());
        if is_export {
            chain.handed_out.get_or_insert(self.reader.place());
            self.exports.has_escaped |= chain.has_variable;
        }
        chain.has_variable |= end.is_none() && matches!(target.written, Written::Name(_));
        let visibility = if is_export {
            Visibility::Public
        } else {
            Visibility::Package
        };
        Some(Naming {
            is_member: true,
            ..Naming::new(self.member_before()?, visibility)
        })
    }

    /// The name of the member that ends here: `b` in `a.b` and `a["b"]`.
    fn member_before(&self) -> Option<u32> {
        let last = self.reader.last();
        let before = last.checked_sub(1)?;
        if self.is_dot(before) {
            Some(last)
        } else {
            self.is_text_index(before.checked_sub(1)?).then_some(before)
        }
    }

    /// Looks whether the operand from `first` up to here gives the object itself away.
    pub(super) fn watch_exports(&mut self, first: u32) {
        let here = self.reader.place();
        let end = self.exports_end(first);
        let is_module = end.is_none() && Word::of(self.token(first)) == Some(Word::Module);
        let is_whole = end == Some(here) || (is_module && here == first + 1);
        let is_computed = is_module && self.is_at(first + 1, Operator::BracketOpen);
        // A question about the object, or its new value.
        let asks = |token| {
            matches!(
                operator_of(self.token(token)),
                Some(
                    Operator::Same
                        | Operator::Different
                        | Operator::SameStrict
                        | Operator::DifferentStrict
                )
            )
        };
        let before = first.saturating_sub(1);
        let is_kept = asks(here)
            || asks(before)
            || self.is_at(here, Operator::And)
            || self.is_at(here, Operator::Equal)
            || keyword_of(self.token(before)) == Some(Keyword::Typeof);
        self.exports.has_escaped |= is_computed || (is_whole && !is_kept);
    }

    /// Reads the value of the variable at `name` with `read`, and follows the variable when the
    /// value is the object: `const a = exports` or `const a = module.exports = {}`.
    pub(super) fn follow_exports<E>(
        &mut self,
        name: u32,
        read: impl FnOnce(&mut Self) -> Result<(), E>,
    ) -> Result<(), E> {
        let end = self.exports_end(self.reader.place());
        let had_escaped = self.exports.has_escaped;
        read(self)?;
        let is_whole = end == Some(self.reader.place());
        if is_whole {
            self.exports.has_escaped = had_escaped;
        }
        if is_whole || end.is_some_and(|end| self.is_at(end, Operator::Equal)) {
            let name = self.token(name).1;
            self.exports.names.insert(name);
        }
        Ok(())
    }
}
