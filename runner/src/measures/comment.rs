//! The `Comment` type.

use crate::counted;
use crate::engine::facts::FileText;

/// A comment of a file as it is written.
#[derive(Clone, Copy, Debug)]
pub(super) struct Comment<'a> {
    /// Its first byte.
    pub(super) start: u32,
    /// Its first line.
    pub(super) first: u32,
    /// Without the line break that ends it.
    pub(super) text: &'a str,
    /// No code stands before it on its line.
    pub(super) is_alone: bool,
}

impl<'a> Comment<'a> {
    /// All of a file, in its order.
    pub(super) fn all(file: &FileText<'a>) -> Vec<Self> {
        let (tokens, text) = (file.tokens, file.text);
        let mut lines = tokens.line_reader();
        let comments = tokens.comments.iter().map(|comment| {
            let (start, end) = (comment.start as usize, comment.end as usize);
            let own = text.get(start..end).unwrap_or_default();
            let first = lines.at(comment.start);
            let from = tokens.line_starts.get(first as usize - 1);
            let before = text.get(from.map_or(start, |&from| from as usize)..start);
            Self {
                start: comment.start,
                first,
                text: std::str::from_utf8(own).unwrap_or_default().trim_end(),
                is_alone: before.is_none_or(|before| before.trim_ascii().is_empty()),
            }
        });
        comments.collect()
    }

    /// Its last line.
    pub(super) fn last(&self) -> u32 {
        counted::add(self.text.len() as u64);
        let breaks = self.text.bytes().filter(|&byte| byte == b'\n').count();
        let breaks = u32::try_from(breaks).unwrap_or(u32::MAX);
        self.first.saturating_add(breaks)
    }
}
