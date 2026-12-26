//! The tree reader for Go.
//!
//! It follows the grammar of the language, one function for each rule. What holds everywhere:
//!
//! - A bracket is left only at its partner, which the lexer has found. So damage inside of one
//!   never reaches the code behind it: what is not understood up to the partner is a gap.
//! - A rule that misses a part writes a gap and stays. The statement around it then skips to its
//!   end, which is a second gap when something stands there.
//! - Lists that grow while others of the same kind are read are stacks: who adds to one takes its
//!   own part off again. So nothing is allocated for each statement.
//!
//! What Go has and the shapes of [`NodeKind`] do not name:
//!
//! - The first part of `if x := f(); x > 0` and of a `switch` stands in the `Condition`.
//! - Parameters of a closure and named results are made in a first `Statement` of the `Block`.
//!   Its token stands before the one of the block.
//! - `:=` always gives a `Define`, also for a name that is already there.
//! - A `var` or `const` at the top of a file is an item and leaves no `Define`: that would hide
//!   the item. `_` leaves none either.
//! - `goto` and `fallthrough` are `Statement`s. The arm of a `fallthrough` has a flag; who follows
//!   the ways through a function must look for the keyword `goto`.
//! - The `count` of a method includes its receiver, as its rows in `Tree::parameters` do.
//! - A conversion such as `[]byte(x)` is a call, because `T(x)` looks like one.

mod declaration;
mod expression;
mod function;
mod loops;
mod operand;
mod statement;
mod switch;
mod types;
mod words;

use super::super::answer::Reason;
use super::super::facts::{
    ArgumentMark, Keyword, NodeIndex, NodeKind, Operator, TokenKind, Tokens,
};
use super::TreeReader;
use expression::Form;

/// See [`tree`](super::tree). The reader stands at the first token.
pub(super) fn tree(reader: TreeReader<'_>) -> Result<(), Reason> {
    let mut go = Go {
        reader,
        scope: Scope::default(),
        is_header: false,
        is_type_switch: false,
        names: Vec::new(),
        arguments: Vec::new(),
        targets: Vec::new(),
        chain: Vec::new(),
        type_items: Vec::new(),
    };
    go.file()
}

/// Where the reader stands.
#[derive(Clone, Copy, Default)]
struct Scope {
    /// The function around it, in `Tree::functions`.
    function: Option<u32>,
    /// The item around it, in `Tree::items`.
    item: Option<u32>,
    /// The loops around it in the same function.
    loops: u8,
    /// It is inside of a function, with a name or without.
    is_local: bool,
}

struct Go<'a> {
    reader: TreeReader<'a>,
    scope: Scope,
    /// In the head of an `if`, `for` or `switch`, outside of brackets. There a `{` after a name
    /// opens the body.
    is_header: bool,
    /// The last `x.(type)` was not yet asked for.
    is_type_switch: bool,
    /// The names of the callees that are being read.
    names: Vec<u32>,
    /// The arguments of the calls that are being read.
    arguments: Vec<ArgumentMark>,
    /// The left sides of the assignments that are being read.
    targets: Vec<Form>,
    /// The `if`s whose chains are being read.
    chain: Vec<NodeIndex>,
    /// The item of each type at the top of the file, by the number of its name.
    type_items: Vec<Option<u32>>,
}

impl Go<'_> {
    fn file(&mut self) -> Result<(), Reason> {
        while self.is_separator() {
            self.reader.step()?;
        }
        // Later it is no declaration, so two files in one leave a gap.
        if self.reader.eat_keyword(Keyword::Package)? {
            self.expect_name()?;
            self.end_statement()?;
        }
        while !self.reader.at_end() {
            let since = self.reader.place();
            if self.is_separator() {
                self.reader.step()?;
                continue;
            }
            self.top_declaration()?;
            self.end_statement()?;
            self.reader.moved(since)?;
        }
        Ok(())
    }

    fn top_declaration(&mut self) -> Result<(), Reason> {
        match self.reader.keyword() {
            Some(Keyword::Import) => self.each_spec(Self::import),
            Some(Keyword::Func) => self.function(),
            _ => {
                self.declaration()?;
                Ok(())
            }
        }
    }

    /// True at `;`, also at one that Go puts in.
    fn is_separator(&self) -> bool {
        self.reader.kind() == TokenKind::LineEnd || self.reader.is_operator(Operator::Semicolon)
    }

    /// True where no statement and no expression goes on.
    fn is_stop(&self) -> bool {
        if let Some(here) = self.reader.operator() {
            return here == Operator::Semicolon || here.is_closing();
        }
        matches!(self.reader.kind(), TokenKind::LineEnd | TokenKind::End)
    }

    /// Goes to the end of the statement. What is left of it is a gap.
    fn end_statement(&mut self) -> Result<(), Reason> {
        if self.is_stop() {
            return Ok(());
        }
        let first = self.reader.place();
        while !self.is_stop() {
            self.reader.skip_group()?;
        }
        self.reader
            .gap(first, self.reader.last(), Reason::UnknownForm);
        Ok(())
    }

    /// Writes that something is missing before the next token.
    fn missing(&mut self) {
        let place = self.reader.place();
        self.reader.gap(place, place, Reason::UnknownForm);
    }

    /// Moves over a name. `None`, and a gap, when there is none.
    fn expect_name(&mut self) -> Result<Option<u32>, Reason> {
        if self.reader.kind() != TokenKind::Name {
            self.missing();
            return Ok(None);
        }
        let name = self.reader.place();
        self.reader.step()?;
        Ok(Some(name))
    }

    /// Moves over the opening bracket here. The result is its partner. Without one, or without a
    /// bracket, there is a gap and `None`.
    fn open_group(&mut self) -> Result<Option<u32>, Reason> {
        if let Some(end) = self.reader.mate() {
            self.reader.step()?;
            return Ok(Some(end));
        }
        match self.reader.operator() {
            Some(Operator::BraceOpen) => self.skip_open_brace()?,
            Some(Operator::ParenOpen | Operator::BracketOpen) => {
                self.missing();
                self.reader.step()?;
            }
            _ => self.missing(),
        }
        Ok(None)
    }

    /// Nobody knows what belongs to a brace without a partner. So all up to the end of the
    /// bracket around it is a gap, and at the top the rest of the file.
    fn skip_open_brace(&mut self) -> Result<(), Reason> {
        let first = self.reader.place();
        while !self.reader.at_end() && !self.is_paired_close() {
            self.reader.skip_group()?;
        }
        self.reader
            .gap(first, self.reader.last(), Reason::UnknownForm);
        Ok(())
    }

    fn is_paired_close(&self) -> bool {
        let place = self.reader.place();
        let mate = self.reader.tokens().mate.get(place as usize);
        mate.is_some_and(|&mate| mate != Tokens::NONE && mate < place)
    }

    /// Moves behind `end`. What is left before it is a gap.
    fn close_group(&mut self, end: u32) -> Result<(), Reason> {
        let first = self.reader.place();
        while self.reader.place() < end {
            self.reader.skip_group()?;
        }
        if first < end {
            self.reader.gap(first, end - 1, Reason::UnknownForm);
        }
        self.reader.step()
    }

    /// True for the name `_`.
    fn is_blank(&self, name: u32) -> bool {
        self.reader.tokens().value.get(name as usize) == Some(&words::BLANK)
    }

    /// Writes a node with nothing below that stands for the name at `token`.
    fn name_node(&mut self, kind: NodeKind, token: u32, flags: u8) -> Result<(), Reason> {
        if self.is_blank(token) {
            return Ok(());
        }
        let node = self.reader.leaf(kind)?;
        self.change(node, token, flags);
        Ok(())
    }

    /// Sets the token and the flags of a node that was opened at another place.
    fn change(&mut self, node: NodeIndex, token: u32, flags: u8) {
        if let Some(node) = self.reader.node(node) {
            node.token = token;
            node.flags = flags;
        }
    }

    fn set_count(&mut self, node: NodeIndex, count: u32) {
        if let Some(node) = self.reader.node(node) {
            node.count = u16::try_from(count).unwrap_or(u16::MAX);
        }
    }
}

/// The length of a list of the tree. The fuel of a file keeps each one far below the limit.
fn length<T>(list: &[T]) -> u32 {
    u32::try_from(list.len()).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests;
