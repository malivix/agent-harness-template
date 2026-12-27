//! The `Tokens` type.

use super::{Comment, FileNames, LineOf, TextGap, TextName, TokenKind};
use crate::counted;

/// The tokens of one file, as columns: a reader that asks only for kinds touches only kinds.
///
/// All columns of a token have one length. The last token is always [`TokenKind::End`]. A worker
/// keeps one `Tokens` and fills it again for each file; [`Scanner::new`] empties it.
///
/// [`Scanner::new`]: crate::engine::Scanner::new
#[derive(Clone, Debug, Default)]
pub struct Tokens {
    /// What it is.
    pub kind: Vec<TokenKind>,
    /// Which one. See [`TokenKind`].
    pub value: Vec<u32>,
    /// The first byte.
    pub start: Vec<u32>,
    /// The byte after the last one.
    pub end: Vec<u32>,
    /// The partner of a bracket or of a template, else [`Tokens::NONE`].
    pub mate: Vec<u32>,
    /// [`Tokens::AFTER_BREAK`] or 0.
    pub flags: Vec<u8>,
    /// The first byte of each line.
    pub line_starts: Vec<u32>,
    /// The comments, in the order of the file.
    pub comments: Vec<Comment>,
    /// What the lexer did not know.
    pub gaps: Vec<TextGap>,
    /// The names that texts use, in the order of the file. Only Rust has them: the texts of the other
    /// languages have tokens for the code inside.
    pub text_names: Vec<TextName>,
    /// The names of this file. Empty in a `KeptFunction`, whose names have project numbers.
    pub names: FileNames,
}

impl Tokens {
    /// No partner.
    pub const NONE: u32 = u32::MAX;

    /// A flag: a line break stands before the token.
    pub const AFTER_BREAK: u8 = 1;

    /// True when a line break stands before `token`. False for one that is not there.
    #[must_use]
    #[inline]
    pub fn is_after_break(&self, token: u32) -> bool {
        let flags = self.flags.get(token as usize);
        flags.is_some_and(|flags| flags & Self::AFTER_BREAK != 0)
    }

    /// How many tokens there are, with the last one.
    #[must_use]
    pub fn len(&self) -> usize {
        self.kind.len()
    }

    /// True before the first file was read.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.kind.is_empty()
    }

    /// The bytes of a token in `text`. Empty when they do not fit.
    #[must_use]
    pub fn text<'a>(&self, token: u32, text: &'a [u8]) -> &'a [u8] {
        counted::add(1);
        let index = token as usize;
        match (self.start.get(index), self.end.get(index)) {
            (Some(&start), Some(&end)) => {
                text.get(start as usize..end as usize).unwrap_or_default()
            }
            _ => &[],
        }
    }

    /// The line of a byte, counted from 1. It searches, so ask for findings and not for each
    /// token; a pass from front to back uses [`Tokens::line_reader`].
    #[must_use]
    pub fn line_of(&self, byte: u32) -> u32 {
        counted::add(1);
        let lines = self.line_starts.partition_point(|&start| start <= byte);
        u32::try_from(lines.max(1)).unwrap_or(u32::MAX)
    }

    /// Lines for bytes that only rise, without a search.
    #[must_use]
    pub fn line_reader(&self) -> LineOf<'_> {
        LineOf::new(&self.line_starts)
    }

    /// Makes room for `count` tokens and not for more.
    pub(in crate::engine) fn reserve(&mut self, count: usize) {
        self.kind.reserve_exact(count);
        self.value.reserve_exact(count);
        self.start.reserve_exact(count);
        self.end.reserve_exact(count);
        self.mate.reserve_exact(count);
        self.flags.reserve_exact(count);
    }

    /// Empties the columns and keeps their memory.
    pub(in crate::engine) fn clear(&mut self) {
        self.kind.clear();
        self.value.clear();
        self.start.clear();
        self.end.clear();
        self.mate.clear();
        self.flags.clear();
        self.line_starts.clear();
        self.comments.clear();
        self.gaps.clear();
        self.text_names.clear();
    }
}
