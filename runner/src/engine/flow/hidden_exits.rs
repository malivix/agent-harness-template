//! Where control can leave without a word that says so.

use super::super::answer::Reason;
use super::super::facts::{KeptFunction, Keyword, Operator, TokenKind};
use super::super::{BitSet, Work};
use super::{Act, FlowGraph, Layout};

impl FlowGraph {
    /// The blocks out of which a panic, an exception or the end of a generator can lead, although no
    /// edge says so. `function` is the one that this graph was made of.
    ///
    /// A block is missing here only when it holds nothing but names, literals, plain writes and
    /// jumps. So calls, `yield`, `await`, arithmetic, indexes and members are all in. That a name
    /// has no value yet, or that memory runs out, does not count.
    ///
    /// Below a `try` the edges of the kind `Error` say where such an exit leads, and the block is
    /// here too. The same holds for a `with` of Python, which can end an error.
    ///
    /// # Errors
    ///
    /// [`Reason::WorkLimit`], [`Reason::Deadline`], or [`Reason::UnknownForm`] for the graph of
    /// another function.
    pub fn hidden_exits(&self, function: &KeptFunction, work: &Work) -> Result<BitSet, Reason> {
        if self.function != function.row {
            return Err(Reason::UnknownForm);
        }
        work.draw(function.tokens.len() as u64 * 4)?;
        let layout = Layout::new(function);
        let mut found = BitSet::default();
        for piece in &self.pieces {
            if let Act::Tokens(first, last) = piece.act
                && (first..last).any(|token| can_leave(&layout, token))
            {
                found.insert(piece.block);
            }
        }
        Ok(found)
    }
}

fn can_leave(layout: &Layout<'_>, token: u32) -> bool {
    match layout.kind(token) {
        TokenKind::Name
        | TokenKind::Number
        | TokenKind::Text
        | TokenKind::LineEnd
        | TokenKind::Indent
        | TokenKind::Dedent
        | TokenKind::Lifetime
        | TokenKind::End => false,
        // The value in a template is turned into a text by its own code.
        TokenKind::TemplateStart | TokenKind::TemplateEnd | TokenKind::Markup => true,
        TokenKind::Keyword => !is_quiet_word(layout.keyword(token)),
        TokenKind::Operator => match layout.operator(token) {
            Some(Operator::ParenOpen) => token.checked_sub(1).is_some_and(|before| {
                layout.kind(before) == TokenKind::Name || layout.opening(before).is_some()
            }),
            Some(
                Operator::ParenClose
                | Operator::Comma
                | Operator::Colon
                | Operator::Semicolon
                | Operator::Equal
                | Operator::Define
                | Operator::FatArrow
                | Operator::And
                | Operator::Or
                | Operator::Coalesce,
            ) => false,
            // `{` can take a value apart, and any other one can have code of its own.
            _ => true,
        },
    }
}

fn is_quiet_word(word: Option<Keyword>) -> bool {
    matches!(
        word,
        Some(
            Keyword::Let
                | Keyword::Const
                | Keyword::Var
                | Keyword::Mut
                | Keyword::If
                | Keyword::Else
                | Keyword::Match
                | Keyword::Switch
                | Keyword::Case
                | Keyword::Default
                | Keyword::While
                | Keyword::Return
                | Keyword::Break
                | Keyword::Continue
                | Keyword::Goto
                | Keyword::Fallthrough
                | Keyword::Pass
                | Keyword::Not
                | Keyword::And
                | Keyword::Or
                | Keyword::Is
                | Keyword::True
                | Keyword::False
                | Keyword::PyTrue
                | Keyword::PyFalse
                | Keyword::PyNone
                | Keyword::Null
        )
    )
}
