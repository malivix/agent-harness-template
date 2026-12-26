//! What all later passes ask of a token: its line and one number that says which text it is.

use super::super::facts::{FileNames, LineCounts, TokenKind, Tokens};
use super::hashes::Seeds;

/// Columns beside those of [`Tokens`], made in one pass.
///
/// The number of a token is below [`TokenFacts::OPERANDS`] for an operator, keyword or template
/// mark, and above for a name, lifetime, number or text. Equal numbers mean equal text and an
/// equal kind, so whoever counts different tokens needs an array and no hash.
#[derive(Debug, Default)]
pub(in crate::engine) struct TokenFacts {
    /// The number of each token.
    pub(in crate::engine) number: Vec<u32>,
    /// The line of each token, counted from 1.
    pub(in crate::engine) line: Vec<u32>,
    /// The code of each number, from the text and a random start.
    pub(in crate::engine) codes: Vec<u64>,
    /// The lines of the file.
    pub(in crate::engine) lines: LineCounts,
    /// How many names the file has.
    names: u32,
}

const CODE: u8 = 1;
const COMMENT: u8 = 2;
/// Operators start here, after the keywords.
const OPERATORS: u32 = 128;
const TEMPLATE_START: u32 = TokenFacts::OPERANDS - 1;
const TEMPLATE_END: u32 = TokenFacts::OPERANDS - 2;

impl TokenFacts {
    /// The first number of a name, lifetime, number or text.
    pub(in crate::engine) const OPERANDS: u32 = 256;
    /// The number of a token that nobody wrote, such as the end of a line in Python.
    pub(in crate::engine) const UNWRITTEN: u32 = u32::MAX;

    /// The facts of the tokens of `text`.
    pub(in crate::engine) fn new(text: &[u8], tokens: &Tokens) -> Self {
        let written = tokens.len().saturating_sub(1);
        let names = tokens.names.len();
        let mut facts = Self {
            number: Vec::with_capacity(written),
            line: Vec::with_capacity(written),
            names,
            ..Self::default()
        };
        let mut literals = FileNames::default();
        let mut lines = tokens.line_reader();
        let mut marks = vec![0_u8; tokens.line_starts.len() + 1];
        for index in 0..written {
            let (start, end) = (tokens.start[index], tokens.end[index]);
            let number = facts.number_of(text, tokens, index, &mut literals);
            let line = lines.at(start);
            facts.number.push(number);
            facts.line.push(line);
            if number != Self::UNWRITTEN {
                mark_lines(tokens, line, end, &mut marks, CODE);
            }
        }
        facts.add_codes(text, tokens, &literals);
        let mut comment_lines = tokens.line_reader();
        for comment in &tokens.comments {
            let line = comment_lines.at(comment.start);
            mark_lines(tokens, line, comment.end, &mut marks, COMMENT);
        }
        facts.lines = counts(text, tokens, &marks);
        facts
    }

    /// The number of the name in `Tokens::names` that this number stands for.
    #[inline]
    pub(in crate::engine) fn name(&self, number: u32) -> Option<u32> {
        let name = number.checked_sub(Self::OPERANDS)?;
        (name < self.names).then_some(name)
    }

    /// The last line of a token. Only a text, a tag or the end of a template has several.
    #[inline]
    pub(in crate::engine) fn last_line(&self, tokens: &Tokens, token: usize) -> u32 {
        let (line, number) = (self.line[token], self.number[token]);
        let is_short = number < Self::OPERANDS && number != TEMPLATE_END;
        if is_short || self.name(number).is_some() {
            return line;
        }
        last_line(tokens, line, tokens.end[token])
    }

    fn number_of(
        &self,
        text: &[u8],
        tokens: &Tokens,
        index: usize,
        literals: &mut FileNames,
    ) -> u32 {
        let value = tokens.value[index];
        match tokens.kind[index] {
            TokenKind::Keyword => value.min(OPERATORS - 1),
            TokenKind::Operator => OPERATORS + value.min(TEMPLATE_END - OPERATORS - 1),
            TokenKind::TemplateStart => TEMPLATE_START,
            TokenKind::TemplateEnd => TEMPLATE_END,
            TokenKind::Name => Self::OPERANDS + value.min(self.names),
            TokenKind::Lifetime => Self::OPERANDS + self.names + value.min(self.names),
            TokenKind::Number | TokenKind::Text | TokenKind::Markup => {
                let literal = literals.add(text, tokens.start[index], tokens.end[index]);
                Self::OPERANDS + 2 * self.names + literal
            }
            TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent | TokenKind::End => {
                Self::UNWRITTEN
            }
        }
    }

    fn add_codes(&mut self, text: &[u8], tokens: &Tokens, literals: &FileNames) {
        let seeds = Seeds::get();
        let names = (0..self.names).map(|name| seeds.text(tokens.names.text(name, text)));
        self.codes
            .extend((0..Self::OPERANDS).map(|number| seeds.number(number)));
        self.codes.extend(names);
        // A lifetime must differ from the name with the same letters.
        let first = self.codes.len() - self.names as usize;
        for name in 0..self.names as usize {
            self.codes.push(self.codes[first + name].rotate_left(1));
        }
        let literals = (0..literals.len()).map(|literal| seeds.text(literals.text(literal, text)));
        self.codes.extend(literals);
    }
}

fn mark_lines(tokens: &Tokens, first: u32, end: u32, marks: &mut [u8], mark: u8) {
    let last = last_line(tokens, first, end);
    if let Some(lines) = marks.get_mut(first as usize..=last as usize) {
        for line in lines {
            *line |= mark;
        }
    }
}

/// The line of the byte before `end`, for a token that starts in `line`.
#[inline]
fn last_line(tokens: &Tokens, line: u32, end: u32) -> u32 {
    let mut last = line;
    while tokens
        .line_starts
        .get(last as usize)
        .is_some_and(|&next| next < end)
    {
        last += 1;
    }
    last
}

fn counts(text: &[u8], tokens: &Tokens, marks: &[u8]) -> LineCounts {
    // After the last line end there is no line, unless something stands there.
    let ends_open = tokens
        .line_starts
        .last()
        .is_some_and(|&last| (last as usize) < text.len());
    let all = tokens.line_starts.len() - usize::from(!ends_open && !tokens.line_starts.is_empty());
    let marks = marks.get(1..=all).unwrap_or_default();
    let number = |fits: fn(u8) -> bool| {
        let lines = marks.iter().filter(|&&mark| fits(mark)).count();
        u32::try_from(lines).unwrap_or(u32::MAX)
    };
    LineCounts {
        all: number(|_| true),
        code: number(|mark| mark & CODE != 0),
        comment: number(|mark| mark & COMMENT != 0),
        blank: number(|mark| mark == 0),
    }
}
