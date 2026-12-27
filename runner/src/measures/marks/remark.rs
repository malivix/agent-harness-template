//! The `Remark` type.

use super::code::Code;

/// Comments that speak to a tool and not to a reader.
#[rustfmt::skip]
const DIRECTIVES: &[&str] = &[
    "noqa", "ruff:", "flake8:", "pylint:", "type:", "pyright:", "mypy:", "nosec", "nolint",
    "eslint", "oxlint", "biome-ignore", "prettier-ignore", "@ts-", "istanbul", "c8 ", "v8 ",
    "pragma:", "fmt:", "isort:", "go:", "lint:", "+build",
];

/// The fewest words of a comment that says why.
const REASON: usize = 2;

/// One line of a comment.
#[derive(Clone, Copy)]
pub(in crate::measures) struct Remark<'a> {
    pub(in crate::measures) line: u32,
    /// Its text without the marks of a comment.
    pub(in crate::measures) text: &'a str,
    /// No code stands on its line.
    pub(in crate::measures) is_alone: bool,
    /// It documents an item, so it can hold an example.
    pub(in crate::measures) is_doc: bool,
}

impl<'a> Remark<'a> {
    /// All of a file, in its order.
    pub(in crate::measures) fn all(code: &Code<'a>) -> Vec<Self> {
        let (tokens, text) = (code.file.tokens, code.file.text);
        let mut lines = tokens.line_reader();
        let mut all = Vec::new();
        for comment in &tokens.comments {
            let (start, end) = (comment.start as usize, comment.end as usize);
            let own = text.get(start..end).unwrap_or_default();
            let own = std::str::from_utf8(own).unwrap_or_default();
            let first = lines.at(comment.start);
            let from = tokens.line_starts.get(first as usize - 1);
            let before = text.get(from.map_or(start, |&from| from as usize)..start);
            let after = text.get(end..).unwrap_or_default();
            let after = after.split(|&byte| byte == b'\n').next();
            let is_blank =
                |part: Option<&[u8]>| part.is_none_or(|part| part.trim_ascii().is_empty());
            let is_alone = is_blank(before) && is_blank(after);
            let starts = |mark: &str| own.starts_with(mark);
            let is_doc = starts("///") || starts("//!") || starts("/**") || starts("/*!");
            all.extend((first..).zip(own.lines()).map(|(line, own)| Self {
                line,
                text: own.trim_matches(|sign: char| sign.is_whitespace() || "/*#!".contains(sign)),
                is_alone,
                is_doc: is_doc || own.trim_start().starts_with('*'),
            }));
        }
        all
    }

    /// True for at least `least` words to a reader. Nobody can tell from the text whether they are
    /// a good reason.
    pub(in crate::measures) fn says(&self, least: usize) -> bool {
        let is_directive = DIRECTIVES.iter().any(|word| self.text.starts_with(word));
        !is_directive && has_words(self.text, least)
    }
}

/// True with a reason in the lines from `first` to `last`, or alone in the line above. A comment behind
/// other code is about that code.
pub(in crate::measures) fn is_explained(remarks: &[Remark<'_>], first: u32, last: u32) -> bool {
    let next = remarks.partition_point(|remark| remark.line + 1 < first);
    let mut near = remarks[next..]
        .iter()
        .take_while(|remark| remark.line <= last);
    near.any(|remark| (remark.is_alone || remark.line >= first) && remark.says(REASON))
}

/// True for at least `least` words with a letter.
pub(in crate::measures) fn has_words(text: &str, least: usize) -> bool {
    let words = text.split_whitespace();
    let words = words.filter(|word| word.contains(char::is_alphabetic));
    words.take(least).count() == least
}
