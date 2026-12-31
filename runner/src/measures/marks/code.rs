//! The `Code` type.

use crate::counted;
use crate::engine::facts::{FileText, FunctionFlags, Keyword, Operator, PathClass, TokenKind};

/// The longest piece of code that a finding quotes.
const QUOTE: usize = 60;

/// One file with short questions to its tokens. A token that is not there has no text and is no
/// operator, so a look past an end needs no test.
pub(in crate::measures) struct Code<'a> {
    pub(in crate::measures) file: &'a FileText<'a>,
    /// First and last token of each test function, rising. One inside of another is left out.
    tests: Vec<(u32, u32)>,
}

impl<'a> Code<'a> {
    pub(in crate::measures) fn new(file: &'a FileText<'a>) -> Self {
        let mut tests: Vec<(u32, u32)> = Vec::new();
        for own in &file.tree.functions {
            let is_inside = tests.last().is_some_and(|last| own.span.first <= last.1);
            if own.flags.has(FunctionFlags::TEST) && !is_inside {
                tests.push((own.span.first, own.span.last));
            }
        }
        Self { file, tests }
    }

    /// Each token and its innermost function, if any.
    pub(in crate::measures) fn tokens_with_owner(
        &self,
    ) -> impl Iterator<Item = (u32, Option<u32>)> + '_ {
        let mut functions = (0u32..).zip(&self.file.tree.functions).peekable();
        let mut stack = Vec::<(u32, u32)>::new();
        (0..self.len()).map(move |token| {
            while stack.last().is_some_and(|&(end, _)| end < token) {
                stack.pop();
            }
            while let Some((row, f)) = functions.next_if(|(_, f)| f.span.first <= token) {
                stack.push((f.span.last, row));
            }
            (token, stack.last().map(|&(_, row)| row))
        })
    }

    pub(in crate::measures) fn len(&self) -> u32 {
        u32::try_from(self.file.tokens.len()).unwrap_or(u32::MAX)
    }

    pub(in crate::measures) fn text(&self, token: u32) -> &'a str {
        let bytes = self.file.tokens.text(token, self.file.text);
        std::str::from_utf8(bytes).unwrap_or_default()
    }

    pub(in crate::measures) fn kind(&self, token: u32) -> TokenKind {
        counted::add(1);
        let kind = self.file.tokens.kind.get(token as usize);
        kind.copied().unwrap_or(TokenKind::End)
    }

    pub(in crate::measures) fn is_name(&self, token: u32) -> bool {
        self.kind(token) == TokenKind::Name
    }

    pub(in crate::measures) fn operator(&self, token: u32) -> Option<Operator> {
        let is_one = self.kind(token) == TokenKind::Operator;
        is_one.then(|| Operator::from_code(self.value(token)))?
    }

    pub(in crate::measures) fn keyword(&self, token: u32) -> Option<Keyword> {
        let is_one = self.kind(token) == TokenKind::Keyword;
        is_one.then(|| Keyword::from_code(self.value(token)))?
    }

    pub(in crate::measures) fn is(&self, token: u32, operator: Operator) -> bool {
        self.operator(token) == Some(operator)
    }

    pub(in crate::measures) fn is_word(&self, token: u32, word: Keyword) -> bool {
        self.keyword(token) == Some(word)
    }

    fn value(&self, token: u32) -> u32 {
        let value = self.file.tokens.value.get(token as usize);
        value.copied().unwrap_or(u32::MAX)
    }

    /// The bracket that belongs to this one.
    pub(in crate::measures) fn mate(&self, token: u32) -> Option<u32> {
        let mate = self.file.tokens.mate.get(token as usize).copied();
        mate.filter(|&mate| mate != crate::engine::facts::Tokens::NONE)
    }

    /// The bracket that closes this one, else the token itself.
    pub(in crate::measures) fn close(&self, token: u32) -> u32 {
        let mate = self.mate(token).filter(|&mate| mate > token);
        mate.unwrap_or(token)
    }

    pub(in crate::measures) fn start(&self, token: u32) -> u32 {
        let start = self.file.tokens.start.get(token as usize);
        start.copied().unwrap_or(u32::MAX)
    }

    pub(in crate::measures) fn line(&self, token: u32) -> u32 {
        self.file.tokens.line_of(self.start(token))
    }

    /// The first token in `line` or behind it.
    pub(in crate::measures) fn first_of(&self, line: u32) -> u32 {
        let starts = &self.file.tokens.line_starts;
        let byte = starts.get(line.saturating_sub(1) as usize);
        let byte = byte.copied().unwrap_or(u32::MAX);
        let before = |&start: &u32| start < byte;
        u32::try_from(self.file.tokens.start.partition_point(before)).unwrap_or(u32::MAX)
    }

    /// True in a file of tests and in a test function.
    pub(in crate::measures) fn is_test(&self, token: u32) -> bool {
        let next = self.tests.partition_point(|&(_, last)| last < token);
        self.file.file.class == PathClass::Test
            || self.tests.get(next).is_some_and(|own| own.0 <= token)
    }

    /// The code from `first` to before `end` in one line, cut when it is long.
    pub(in crate::measures) fn quote(&self, first: u32, end: u32) -> String {
        let mut quote = String::new();
        let mut before = None;
        for token in first..end.min(self.len()) {
            let text = self.text(token).trim();
            if text.is_empty() {
                continue;
            }
            if before.is_some_and(|before| before != self.start(token)) {
                quote.push(' ');
            }
            quote.push_str(text);
            if quote.len() > QUOTE {
                let short: String = quote.chars().take(QUOTE).collect();
                return format!("{short}...");
            }
            before = self.file.tokens.end.get(token as usize).copied();
        }
        quote
    }
}
