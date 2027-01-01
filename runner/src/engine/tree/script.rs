//! The tree reader for TypeScript and JavaScript.
//!
//! [`Script`] walks the tokens once from front to back. Every way back into itself goes through
//! [`Script::statement`], [`Script::expression`], a pattern, a template or a type, and each of
//! these takes a level. An operand and its operators are a loop, so `a + b + c` stays flat.
//!
//! **What is unclear is looked up, not tried.** Brackets know their partner, so one look at the
//! token behind `)` tells an arrow function from a group. Only types need a longer look: see
//! [`types`]. Nothing is read twice and taken back.
//!
//! **A form that does not fit leaves a gap.** After each statement stands a semicolon, a line
//! break or a closing bracket; after each group its partner. Where that is not so, the reader
//! has lost the thread, and [`Script::unknown_here`] says it.
//!
//! **What grows faster than the text.** The nodes of a test move when its `?` comes. So a test
//! inside a test inside a test costs more with each level. From about 60 levels on a small file
//! ends as [`Reason::OutOfFuel`].

mod arrow;
mod call;
mod class;
mod common;
mod declaration;
mod expression;
mod function;
mod group;
mod import;
mod item;
mod literal;
mod object;
mod operand;
pub(in crate::engine) use operand::starts_operand;
mod pattern;
mod scope;
mod statement;
mod switch;
mod template;
mod type_body;
mod types;
mod word;

use super::super::answer::Reason;
use super::super::facts::{
    ArgumentMark, Keyword, MemberMark, NodeIndex, Operator, ParameterMark, Rows, SourceLanguage,
    TokenKind, Tokens,
};
use super::TreeReader;
use arrow::ColonLook;
use common::Exports;
use scope::Scope;
use types::TypeLooks;
use word::Word;

/// See [`tree`](super::tree). The reader stands at the first token.
pub(super) fn tree(reader: TreeReader<'_>, language: SourceLanguage) -> Result<(), Reason> {
    let mut script = Script {
        reader,
        gives_types: language != SourceLanguage::JavaScript,
        scope: Scope::default(),
        is_exported: false,
        looks: TypeLooks::default(),
        colons: Vec::new(),
        exported: Vec::new(),
        exports: Exports::default(),
        ifs: Vec::new(),
        segments: Vec::new(),
        arguments: Vec::new(),
        parameters: Vec::new(),
        members: Vec::new(),
    };
    while !script.reader.at_end() {
        let since = script.reader.place();
        script.statement()?;
        script.reader.moved(since)?;
    }
    script.publish()
}

/// The reader with what it knows of the place where it stands.
///
/// The last four lists are stacks. The rows of one call, function or class must stand together
/// in the tree, but another one can begin between them: `f(1, g(2), 3)`. So rows wait here until
/// their owner ends.
struct Script<'a> {
    reader: TreeReader<'a>,
    /// A call can give types, as in `f<T>(x)`. In JavaScript that compares.
    gives_types: bool,
    scope: Scope,
    /// The next declaration stands behind `export`.
    is_exported: bool,
    looks: TypeLooks,
    /// Looks for the end of a branch that the reader has not passed.
    colons: Vec<ColonLook>,
    /// The numbers of the names in `export { a, b }`, which can stand before their declaration.
    exported: Vec<u32>,
    exports: Exports,
    /// The nodes of open chains of `else if`.
    ifs: Vec<NodeIndex>,
    segments: Vec<u32>,
    arguments: Vec<ArgumentMark>,
    parameters: Vec<ParameterMark>,
    members: Vec<MemberMark>,
}

impl Script<'_> {
    /// Says that the token here does not fit. It does not move.
    fn unknown_here(&mut self) {
        let place = self.reader.place();
        let last = self.reader.tree().gaps.last();
        if last.is_none_or(|gap| gap.span.last != place) {
            self.reader.gap(place, place, Reason::UnknownForm);
        }
    }

    /// Moves over `operator`, or leaves a gap when something else stands here.
    fn expect(&mut self, operator: Operator) -> Result<(), Reason> {
        if !self.reader.eat_operator(operator)? {
            self.unknown_here();
        }
        Ok(())
    }

    /// Moves over the opening bracket here. The result is the place of its partner. Without one
    /// the bracket is a gap, and what follows is read as if it was not there.
    fn enter_group(&mut self) -> Result<Option<u32>, Reason> {
        let mate = self.reader.mate();
        if mate.is_none() {
            self.unknown_here();
        }
        self.reader.step()?;
        Ok(mate)
    }

    /// Moves behind the closing bracket at `mate`. Tokens before it that nobody read are a gap.
    fn leave_group(&mut self, mate: u32) -> Result<(), Reason> {
        let first = self.reader.place();
        if first < mate {
            self.reader.gap(first, mate - 1, Reason::UnknownForm);
        }
        while self.reader.place() <= mate && !self.reader.at_end() {
            self.reader.step()?;
        }
        Ok(())
    }

    /// The end of a statement: a semicolon, a line break or a closing bracket.
    fn end_statement(&mut self) -> Result<(), Reason> {
        let is_ended = self.reader.eat_operator(Operator::Semicolon)?
            || self.reader.is_after_break()
            || self.reader.is_operator(Operator::BraceClose)
            || self.reader.at_end();
        if !is_ended {
            self.unknown_here();
        }
        Ok(())
    }

    fn is_word(&self, word: Word) -> bool {
        self.word_ahead(0) == Some(word)
    }

    fn word_ahead(&self, offset: u32) -> Option<Word> {
        Word::of(self.reader.ahead(offset))
    }

    fn eat_word(&mut self, word: Word) -> Result<bool, Reason> {
        let is_here = self.is_word(word);
        if is_here {
            self.reader.step()?;
        }
        Ok(is_here)
    }

    fn is_operator_ahead(&self, offset: u32, operator: Operator) -> bool {
        self.reader.ahead(offset) == operator_token(operator)
    }

    /// True when no line break stands before the token `offset` places on.
    fn is_near(&self, offset: u32) -> bool {
        !self.is_broken(self.reader.place().saturating_add(offset))
    }

    /// True when a line break stands before `token`, or when there is no such token.
    fn is_broken(&self, token: u32) -> bool {
        let flags = self.reader.tokens().flags.get(token as usize);
        flags.is_none_or(|flags| flags & Tokens::AFTER_BREAK != 0)
    }
}

/// Kind and value of a token.
type Pair = (TokenKind, u32);

const fn operator_token(operator: Operator) -> Pair {
    (TokenKind::Operator, operator.code())
}

fn operator_of((kind, value): Pair) -> Option<Operator> {
    (kind == TokenKind::Operator).then(|| Operator::from_code(value))?
}

fn keyword_of((kind, value): Pair) -> Option<Keyword> {
    (kind == TokenKind::Keyword).then(|| Keyword::from_code(value))?
}

/// A length as a position. The fuel of a file allows far fewer.
fn row(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

/// Moves the rows that wait above `base` into `list` of the tree.
fn settle<T: Copy>(waiting: &mut Vec<T>, base: usize, list: &mut Vec<T>) -> Rows {
    let start = row(list.len());
    list.extend_from_slice(waiting.get(base..).unwrap_or_default());
    waiting.truncate(base);
    Rows {
        start,
        end: row(list.len()),
    }
}

#[cfg(test)]
mod tests;
