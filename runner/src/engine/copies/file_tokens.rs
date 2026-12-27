//! The `FileTokens` type.

use super::super::answer::{LineRange, Reason};
use super::super::facts::{CopyMark, FileId, SourceSet, TokenKind, Tokens};
use super::super::project::copy_windows::WINDOW;
use super::super::project::copy_windows::copy_marks;
use super::super::project::token_facts::TokenFacts;
use super::super::{ByteSource, Fuel, Work, lexer};
use super::CopySpan;

// Kinds beside the keywords, whose codes are below 256.
const OPERATORS: u32 = 256;
const NAME: u32 = 512;
/// Any lifetime, number or text.
const VALUE: u32 = 513;
const TEMPLATE_START: u32 = 514;
const TEMPLATE_END: u32 = 515;

/// The tokens of one file as the search compares them. A position counts only tokens that
/// somebody wrote, so the end of a line in Python is none.
///
/// Two tokens are equal here exactly when they are for the windows of the record. The marks tell
/// lifetimes from names too, and count them as values.
#[derive(Debug, Default)]
pub(super) struct FileTokens {
    pub(super) file: Option<FileId>,
    text: Vec<u8>,
    tokens: Tokens,
    /// What each position is. All names are one kind, and so are all values.
    pub(super) kinds: Vec<u16>,
    /// The token at each position.
    numbers: Vec<u32>,
}

impl FileTokens {
    /// Reads another file and keeps the memory.
    pub(super) fn read(
        &mut self,
        sources: &SourceSet,
        file: FileId,
        bytes: &dyn ByteSource,
        work: &Work,
    ) -> Result<(), Reason> {
        let source = sources.file(file).ok_or(Reason::PartUnread)?;
        let language = source.language.ok_or(Reason::PartUnread)?;
        bytes.read(source, &mut self.text)?;
        let mut fuel = Fuel::for_text(self.text.len());
        lexer::tokens(language, &self.text, &mut fuel, &mut self.tokens)?;
        work.draw(self.tokens.len() as u64)?;
        self.file = Some(file);
        self.kinds.clear();
        self.numbers.clear();
        let tokens = self.tokens.kind.iter().zip(&self.tokens.value);
        for (number, (kind, &value)) in (0..).zip(tokens) {
            let kind = match kind {
                TokenKind::Keyword => value,
                TokenKind::Operator => OPERATORS + value,
                TokenKind::Name => NAME,
                TokenKind::Lifetime | TokenKind::Number | TokenKind::Text | TokenKind::Markup => {
                    VALUE
                }
                TokenKind::TemplateStart => TEMPLATE_START,
                TokenKind::TemplateEnd => TEMPLATE_END,
                TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent | TokenKind::End => {
                    continue;
                }
            };
            self.kinds.push(u16::try_from(kind).unwrap_or(u16::MAX));
            self.numbers.push(number);
        }
        Ok(())
    }

    pub(super) fn marks(&self) -> Vec<CopyMark> {
        copy_marks(&TokenFacts::new(&self.text, &self.tokens))
    }

    /// The position of a token, or the next one.
    pub(super) fn position(&self, token: u32) -> usize {
        self.numbers.partition_point(|&number| number < token)
    }

    /// `length` positions from `start` on.
    pub(super) fn span(&self, start: usize, length: usize) -> CopySpan {
        let (first, last) = (self.numbers[start], self.numbers[start + length - 1]);
        CopySpan {
            file: self.file.unwrap_or(FileId(u32::MAX)),
            lines: LineRange {
                first: self.tokens.line_of(self.tokens.start[first as usize]),
                last: self.tokens.line_of(self.tokens.end[last as usize] - 1),
            },
            token: first,
        }
    }

    /// The lines of the windows at `starts`, which are sorted.
    pub(super) fn windows_at(&self, starts: &[usize]) -> Vec<LineRange> {
        let mut found: Vec<LineRange> = Vec::new();
        for &start in starts {
            let lines = self.span(start, WINDOW).lines;
            match found.last_mut().filter(|last| last.touches(lines)) {
                Some(last) => last.last = last.last.max(lines.last),
                None => found.push(lines),
            }
        }
        found
    }
}
