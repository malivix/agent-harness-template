//! The tree reader for Python.
//!
//! One type, [`Python`], reads the file from front to back; each file below holds the rules for
//! one part of the language. What holds in all of them:
//!
//! - A rule that meets a token it does not know writes a gap and leaves the token alone. The
//!   bracket or the line around it then skips to its own end, so the next statement is read again.
//! - Only expressions, blocks, targets, patterns and holes of f-strings call themselves, and each
//!   of them counts a level. All chains are loops.
//! - A name is written with `Define` at its first place in a scope and with `Assign` later.
//!   [`Names`] knows which it is.
//!
//! **What grows faster than the text.** The nodes in front of an `if` or a `for` move when that
//! word comes. So a ternary inside the first part of a ternary, or a generator inside the first
//! part of a generator, costs more with each level. From about 80 levels on a small file ends as
//! [`Reason::OutOfFuel`].

mod blocks;
mod calls;
mod classes;
mod context;
mod expressions;
mod functions;
mod groups;
mod imports;
mod matches;
mod names;
mod operators;
mod patterns;
mod simple;
mod statements;
mod target;
mod targets;
mod texts;
mod value;

use super::super::answer::Reason;
use super::super::facts::{
    ArgumentMark, ItemKind, ItemMark, LiteralUse, MemberMark, Node, NodeIndex, NodeKind, Operator,
    Rows, TokenGap, TokenKind, TokenSpan, Tokens,
};
use super::TreeReader;
use context::Context;
use names::Names;

/// See [`tree`](super::tree). The reader stands at the first token.
pub(super) fn tree(reader: TreeReader<'_>) -> Result<(), Reason> {
    let count = reader.tokens().names.len() as usize;
    let mut python = Python {
        reader,
        context: Context::default(),
        names: Names::new(count),
        fields: Names::new(count),
        arguments: Vec::new(),
        members: Vec::new(),
        end: 0,
    };
    while !python.reader.at_end() {
        let since = python.reader.place();
        python.statement()?;
        python.reader.moved(since)?;
    }
    Ok(())
}

/// The words that the lexer gives the first numbers.
const MATCH: (TokenKind, u32) = (TokenKind::Name, 0);
const CASE: (TokenKind, u32) = (TokenKind::Name, 1);
const TYPE: (TokenKind, u32) = (TokenKind::Name, 2);
const UNDERSCORE: (TokenKind, u32) = (TokenKind::Name, 3);
const LAZY: (TokenKind, u32) = (TokenKind::Name, 4);

struct Python<'a> {
    reader: TreeReader<'a>,
    /// Where the reader stands. A function and a class have their own.
    context: Context,
    /// The names that the scope has made.
    names: Names,
    /// The items of the file, or the members of the class with those of `self` in its methods.
    fields: Names,
    /// Arguments of calls that are still open. The rows of one call must stand together.
    arguments: Vec<ArgumentMark>,
    /// Members of classes that are still open, for the same reason.
    members: Vec<MemberMark>,
    /// The last token of the statement that was read last.
    end: u32,
}

impl Python<'_> {
    fn is(&self, operator: Operator) -> bool {
        self.reader.is_operator(operator)
    }

    fn eat(&mut self, operator: Operator) -> Result<bool, Reason> {
        self.reader.eat_operator(operator)
    }

    fn is_next(&self, operator: Operator) -> bool {
        self.reader.ahead(1) == (TokenKind::Operator, operator.code())
    }

    fn is_after(&self, operator: Operator) -> bool {
        self.is_at(self.reader.last(), operator)
    }

    fn is_at(&self, token: u32, operator: Operator) -> bool {
        let tokens = self.reader.tokens();
        tokens.kind.get(token as usize) == Some(&TokenKind::Operator)
            && tokens.value.get(token as usize) == Some(&operator.code())
    }

    /// The partner of any token, else [`Tokens::NONE`].
    fn mate_of(&self, token: u32) -> u32 {
        let mates = &self.reader.tokens().mate;
        mates.get(token as usize).copied().unwrap_or(Tokens::NONE)
    }

    /// Reads a part of the tree below a node of its own.
    fn below(
        &mut self,
        kind: NodeKind,
        read: impl FnOnce(&mut Self) -> Result<(), Reason>,
    ) -> Result<NodeIndex, Reason> {
        let node = self.reader.open(kind)?;
        read(self)?;
        self.reader.close(node);
        Ok(node)
    }

    fn set_flag(&mut self, node: NodeIndex, flag: u8) {
        if let Some(node) = self.reader.node(node) {
            node.flags |= flag;
        }
    }

    fn set_count(&mut self, node: NodeIndex, count: u32) {
        if let Some(node) = self.reader.node(node) {
            node.count = u16::try_from(count).unwrap_or(u16::MAX);
        }
    }

    /// Reads with another use for the literals.
    fn using<T>(
        &mut self,
        usage: LiteralUse,
        read: impl FnOnce(&mut Self) -> Result<T, Reason>,
    ) -> Result<T, Reason> {
        let before = std::mem::replace(&mut self.context.usage, usage);
        let result = read(self);
        self.context.usage = before;
        result
    }

    /// Reads an expression that stands in no statement, such as the default of a parameter. It
    /// gets a statement of its own when it leaves a node.
    fn loose(&mut self) -> Result<(), Reason> {
        let start = self.reader.moment();
        let before = self.reader.tree().nodes.len();
        self.expression()?;
        if self.reader.tree().nodes.len() > before {
            let node = self.reader.wrap(start, NodeKind::Statement)?;
            self.reader.close(node);
        }
        Ok(())
    }

    /// Writes that the next token was not expected.
    fn unknown(&mut self) {
        let here = self.reader.place();
        self.gap(here, here);
    }

    fn gap(&mut self, first: u32, last: u32) {
        // Several rules can stop at the same token.
        if let Some(TokenGap { span, .. }) = self.reader.tree().gaps.last_mut()
            && span.first == first
        {
            span.last = span.last.max(last);
            return;
        }
        self.reader.gap(first, last, Reason::UnknownForm);
    }

    /// Moves up to `end`, which is a closing bracket, and makes a gap of what is left before it.
    fn skip_to(&mut self, end: u32) -> Result<(), Reason> {
        let here = self.reader.place();
        if here < end {
            self.gap(here, end - 1);
            while self.reader.place() < end {
                self.reader.step()?;
            }
        }
        Ok(())
    }

    /// Moves behind the closing bracket at `end`.
    fn leave_group(&mut self, end: u32) -> Result<(), Reason> {
        self.skip_to(end)?;
        self.reader.step()
    }

    /// Adds an item and gives its row. Its span is set at its end.
    fn add_item(&mut self, first: u32, kind: ItemKind) -> u32 {
        let name = self.reader.place();
        let span = TokenSpan { first, last: name };
        let item = ItemMark {
            name,
            kind,
            visibility: self.visibility(name),
            signature: span,
            span,
            is_local: self.context.function.is_some(),
            owner: self.context.owner,
        };
        let items = &mut self.reader.tree().items;
        items.push(item);
        row(items.len()) - 1
    }
}

/// The length of a list as a row. The fuel of a file allows far fewer than `u32::MAX`.
fn row(length: usize) -> u32 {
    u32::try_from(length).unwrap_or(u32::MAX)
}

fn rows(start: usize, end: usize) -> Rows {
    Rows {
        start: row(start),
        end: row(end),
    }
}

/// The flag of a block behind `else`.
const ELSE: u8 = Node::ELSE;

#[cfg(test)]
mod tests;
