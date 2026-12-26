//! The tree reader for Rust: it goes down through items, statements and expressions.
//!
//! It keeps what [`NodeKind`] asks for and steps over the rest. Where the grammar does not go on
//! as expected, the tokens up to the next place that is known become a gap. So a file with a
//! form that is new to it never gives a tree that looks whole.
//!
//! What stands inside `name!(...)` is known only to the macro. `macros.rs` says what is read of
//! it all the same, and how a function shows that a part of it was not.

mod attributes;
mod blocks;
mod calls;
mod closures;
mod control;
mod expressions;
mod functions;
mod imports;
mod items;
mod macros;
mod operand;
mod paths;
mod patterns;
mod scope;
mod type_items;
mod types;
mod values;
mod words;

use super::super::answer::Reason;
use super::super::facts::{
    ArgumentMark, Keyword, LiteralMark, LiteralUse, Node, NodeIndex, NodeKind, Operator, Rows,
    TokenGap, TokenKind, TokenSpan, Tokens,
};
use super::TreeReader;
use scope::{Around, Scope};

/// See [`tree`](super::tree). The reader stands at the first token.
pub(super) fn tree(reader: TreeReader<'_>) -> Result<(), Reason> {
    let mut reader = Reader {
        on: reader,
        scope: Scope::default(),
        names: Vec::new(),
        arguments: Vec::new(),
        chained: Vec::new(),
        split: (0, 0),
        is_sure: false,
    };
    let end = position(reader.on.tokens().len()).saturating_sub(1);
    reader.items(end)
}

/// The state of the reader. The lists are stacks: a rule adds to one and takes the same off
/// again, so no rule needs a list of its own.
struct Reader<'a> {
    on: TreeReader<'a>,
    scope: Scope,
    /// The names of the chains and import paths that are being read.
    names: Vec<u32>,
    /// The arguments of the calls that are being read. Those of one call must stand together in
    /// the tree, and another call can stand between them here.
    arguments: Vec<ArgumentMark>,
    /// The open links of `else if` chains.
    chained: Vec<NodeIndex>,
    /// A token, and how many of its characters were read: `>>` can close two lists of types.
    split: (u32, u8),
    /// The pattern that is being read fits always.
    is_sure: bool,
}

type Done<T = ()> = Result<T, Reason>;

impl Reader<'_> {
    /// Goes into the bracket here. The result is the place of its partner. Without a partner
    /// nothing says where its content ends, so all up to the end of the bracket around it is a
    /// gap.
    fn open_group(&mut self) -> Done<Option<u32>> {
        if let Some(end) = self.on.mate() {
            self.on.step()?;
            return Ok(Some(end));
        }
        let first = self.on.place();
        self.on.step()?;
        while !self.on.at_end() && !self.closes_outer() {
            self.on.skip_group()?;
        }
        self.gap_since(first);
        Ok(None)
    }

    /// True at a closing bracket that has a partner.
    fn closes_outer(&self) -> bool {
        let place = self.on.place();
        let mate = self.on.tokens().mate.get(place as usize);
        mate.is_some_and(|&mate| mate != Tokens::NONE && mate < place)
    }

    /// Leaves the group that ends at `end`. What was not read of it is a gap.
    fn close_group(&mut self, end: u32) -> Done {
        self.unread_until(end)?;
        self.on.step()
    }

    /// Makes a gap of all up to `end`, when the reader is not there yet.
    fn unread_until(&mut self, end: u32) -> Done {
        let first = self.on.place();
        if first < end {
            self.skip_until(end)?;
            self.gap_since(first);
        }
        Ok(())
    }

    fn skip_until(&mut self, end: u32) -> Done {
        while self.on.place() < end {
            self.on.skip_group()?;
        }
        Ok(())
    }

    /// The tokens from `first` up to here are a gap.
    fn gap_since(&mut self, first: u32) {
        let last = self.on.last().max(first);
        self.on.gap(first, last, Reason::UnknownForm);
    }

    /// The token here is not what the grammar asks for. It stays, and the rule around it goes on
    /// with it.
    fn unexpected(&mut self) {
        let place = self.on.place();
        // Two missing parts in a row, such as a `:` and its type, are one gap.
        let is_known = |gap: &TokenGap| gap.span.first == place && gap.span.last == place;
        if !self.on.tree().gaps.last().is_some_and(is_known) {
            self.on.gap(place, place, Reason::UnknownForm);
        }
    }

    /// Moves over `operator`, or marks a gap when something else is here.
    fn expect(&mut self, operator: Operator) -> Done<bool> {
        if operator == Operator::Semicolon && self.scope.macro_end == Some(self.on.place()) {
            // `thread_local! { static A: u8 = 1 }`.
            return Ok(true);
        }
        let is_here = self.on.eat_operator(operator)?;
        if !is_here {
            self.unexpected();
        }
        Ok(is_here)
    }

    /// Ends a round over a list with commas: moves over the comma, or makes a gap of all up to
    /// the next one. It always moves on or stands at `end`.
    fn next_in_list(&mut self, end: u32) -> Done {
        let first = self.on.place();
        if first >= end || self.on.eat_operator(Operator::Comma)? {
            return Ok(());
        }
        while self.on.place() < end && !self.on.is_operator(Operator::Comma) {
            self.on.skip_group()?;
        }
        self.gap_since(first);
        self.on.eat_operator(Operator::Comma)?;
        Ok(())
    }

    fn is_word(&self, word: u32) -> bool {
        self.on.ahead(0) == (TokenKind::Name, word)
    }

    fn operator_ahead(&self, offset: u32) -> Option<Operator> {
        match self.on.ahead(offset) {
            (TokenKind::Operator, code) => Operator::from_code(code),
            _ => None,
        }
    }

    fn keyword_ahead(&self, offset: u32) -> Option<Keyword> {
        match self.on.ahead(offset) {
            (TokenKind::Keyword, code) => Keyword::from_code(code),
            _ => None,
        }
    }

    /// Kind and value of any token. Draw fuel for those far away.
    fn token(&self, token: u32) -> (TokenKind, u32) {
        let tokens = self.on.tokens();
        let index = token as usize;
        match (tokens.kind.get(index), tokens.value.get(index)) {
            (Some(&kind), Some(&value)) => (kind, value),
            _ => (TokenKind::End, 0),
        }
    }

    /// The place behind the token or the group at `place`. `None` at the end of the group around.
    fn next_beside(&self, place: u32) -> Option<u32> {
        let mate = *self.on.tokens().mate.get(place as usize)?;
        if mate == Tokens::NONE {
            return (self.token(place).0 != TokenKind::End).then_some(place + 1);
        }
        (mate > place).then_some(mate + 1)
    }

    fn operator_at(&self, token: u32) -> Option<Operator> {
        match self.token(token) {
            (TokenKind::Operator, code) => Operator::from_code(code),
            _ => None,
        }
    }

    fn token_is(&self, token: u32, operator: Operator) -> bool {
        self.token(token) == (TokenKind::Operator, operator.code())
    }

    fn span_since(&self, first: u32) -> TokenSpan {
        let last = self.on.last().max(first);
        TokenSpan { first, last }
    }

    /// Starts a node that begins at an earlier token, such as the label of a loop.
    fn open_at(&mut self, kind: NodeKind, token: u32) -> Done<NodeIndex> {
        let node = self.on.open(kind)?;
        self.change(node, |node| node.token = token);
        Ok(node)
    }

    fn change(&mut self, node: NodeIndex, change: impl FnOnce(&mut Node)) {
        if let Some(node) = self.on.node(node) {
            change(node);
        }
    }

    /// Writes the number or text here and moves over it.
    fn literal(&mut self, usage: LiteralUse) -> Done {
        let (token, function) = (self.on.place(), self.scope.function);
        self.on.tree().literals.push(LiteralMark {
            token,
            function,
            usage,
        });
        self.on.step()
    }

    /// Reads something that can hold expressions at a place where the tree has no node for them
    /// yet, such as the length in the type of a field. There they get a statement.
    fn loose(&mut self, read: impl FnOnce(&mut Self) -> Done) -> Done {
        let around = self.scope.around;
        if around == Around::Expression {
            return read(self);
        }
        if around == Around::Signature && self.scope.early_block.is_none() {
            self.scope.early_block = Some(self.on.open(NodeKind::Block)?);
        }
        self.scope.around = Around::Expression;
        let before = self.list_lengths();
        let node = self.on.open(NodeKind::Statement)?;
        read(self)?;
        self.on.close(node);
        self.scope.around = around;
        if self.list_lengths() != before {
            // A type or function in there broke the row of members or parameters around it.
            self.unexpected();
        }
        Ok(())
    }

    fn list_lengths(&mut self) -> [usize; 3] {
        let tree = self.on.tree();
        [tree.members.len(), tree.parameters.len(), tree.bases.len()]
    }
}

/// The place of the next row in a list, or a count.
fn position(length: usize) -> u32 {
    // A file has at most 2 million tokens, and its fuel allows few rows for each.
    u32::try_from(length).unwrap_or(u32::MAX)
}

/// The rows from `start` up to the end of a list with this length.
fn rows(start: usize, length: usize) -> Rows {
    Rows {
        start: position(start),
        end: position(length),
    }
}

#[cfg(test)]
mod tests;
