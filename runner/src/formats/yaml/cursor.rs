//! The `Cursor` type. The readers of YAML, SQL, contracts, Terraform and style sheets share it.

use crate::engine::answer::Reason;

/// A place in a text that only moves forward, with its line.
#[derive(Debug)]
pub(in crate::formats) struct Cursor<'a> {
    text: &'a str,
    at: usize,
    line: u32,
    line_start: usize,
}

impl<'a> Cursor<'a> {
    /// The start of `text`, after its byte order mark.
    pub(in crate::formats) fn new(text: &'a str) -> Self {
        Self {
            text: text.strip_prefix('\u{feff}').unwrap_or(text),
            at: 0,
            line: 1,
            line_start: 0,
        }
    }

    /// The next byte, or 0 at the end.
    pub(in crate::formats) fn peek(&self) -> u8 {
        self.peek_at(0)
    }

    /// The byte `ahead` of the next one, or 0 after the end.
    pub(in crate::formats) fn peek_at(&self, ahead: usize) -> u8 {
        let byte = self.text.as_bytes().get(self.at + ahead);
        byte.copied().unwrap_or(0)
    }

    pub(in crate::formats) fn is_end(&self) -> bool {
        self.at >= self.text.len()
    }

    /// The number of bytes before the next one.
    pub(in crate::formats) fn place(&self) -> usize {
        self.at
    }

    pub(in crate::formats) fn line(&self) -> u32 {
        self.line
    }

    /// The bytes of the line before the next one.
    pub(in crate::formats) fn column(&self) -> usize {
        self.at - self.line_start
    }

    pub(in crate::formats) fn starts_with(&self, words: &str) -> bool {
        self.rest().starts_with(words.as_bytes())
    }

    /// The text from `start` to here. Readers stop only at ASCII, so it is never cut in a letter.
    pub(in crate::formats) fn since(&self, start: usize) -> &'a str {
        self.text.get(start..self.at).unwrap_or_default()
    }

    /// Moves over `count` bytes, or to the end.
    pub(in crate::formats) fn bump(&mut self, count: usize) {
        for _ in 0..count.min(self.text.len() - self.at) {
            self.step();
        }
    }

    /// Moves over `words` when they are next.
    pub(in crate::formats) fn eat(&mut self, words: &str) -> bool {
        let is_next = self.starts_with(words);
        if is_next {
            self.bump(words.len());
        }
        is_next
    }

    /// Moves over all bytes that fit and gives them.
    pub(in crate::formats) fn take(&mut self, fits: impl Fn(u8) -> bool) -> &'a str {
        let start = self.at;
        while !self.is_end() && fits(self.peek()) {
            self.step();
        }
        self.since(start)
    }

    /// Moves behind the next `end`, or fails when there is none.
    pub(in crate::formats) fn pass(&mut self, end: &str) -> Result<(), Reason> {
        while !self.is_end() {
            if self.eat(end) {
                return Ok(());
            }
            self.step();
        }
        Err(Reason::UnknownForm)
    }

    /// Moves over a text in quotes. After one of `openers`, such as `${`, code follows up to its
    /// `}`, and that code can hold texts again.
    pub(in crate::formats) fn pass_text(&mut self, openers: &[&str]) -> Result<(), Reason> {
        // The byte that ends each open part, from the outside in.
        let mut ends = vec![self.peek()];
        self.bump(1);
        while let Some(&end) = ends.last() {
            if self.is_end() {
                return Err(Reason::UnknownForm);
            }
            let byte = self.peek();
            if byte == end {
                ends.pop();
                self.bump(1);
            } else if end == b'}' {
                match byte {
                    b'"' | b'\'' => ends.push(byte),
                    b'{' => ends.push(b'}'),
                    _ => {}
                }
                self.bump(1);
            } else if byte == b'\\' {
                self.bump(2);
            } else if byte == b'\n' {
                return Err(Reason::UnknownForm);
            } else if openers.iter().any(|opener| self.starts_with(opener)) {
                ends.push(b'}');
                self.bump(2);
            } else if byte == b'$' && self.peek_at(1) == b'$' {
                // `$${` is the text `${`.
                self.bump(2);
            } else {
                self.bump(1);
            }
        }
        Ok(())
    }

    fn rest(&self) -> &'a [u8] {
        self.text.as_bytes().get(self.at..).unwrap_or_default()
    }

    fn step(&mut self) {
        let is_break = self.peek() == b'\n';
        self.at += 1;
        if is_break {
            self.line = self.line.saturating_add(1);
            self.line_start = self.at;
        }
    }
}
