//! The `Words` type: what Protocol Buffers and `GraphQL` are written with.

use super::super::yaml::Cursor;
use crate::engine::answer::Reason;

/// Which signs a language has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Idl {
    /// Comments with `//` and `/*`.
    Protobuf,
    /// Comments with `#`, and texts over more lines.
    GraphQl,
}

/// A name, a number or a sign.
#[derive(Clone, Copy, Debug)]
pub(super) struct Word<'a> {
    pub(super) text: &'a str,
    pub(super) line: u32,
}

/// The words of a file. A text in quotes is one word, with its quotes.
#[derive(Debug)]
pub(super) struct Words<'a> {
    all: Vec<Word<'a>>,
    at: usize,
}

impl<'a> Words<'a> {
    pub(super) fn new(text: &'a str, idl: Idl) -> Result<Self, Reason> {
        let mut cursor = Cursor::new(text);
        let mut all = Vec::new();
        loop {
            // A comma means nothing in GraphQL.
            cursor.take(|byte| byte.is_ascii_whitespace() || (byte == b',' && idl == Idl::GraphQl));
            if cursor.is_end() {
                return Ok(Self { all, at: 0 });
            }
            let has_slashes = idl == Idl::Protobuf;
            if (has_slashes && cursor.starts_with("//")) || (!has_slashes && cursor.peek() == b'#')
            {
                cursor.take(|byte| byte != b'\n');
                continue;
            }
            if has_slashes && cursor.eat("/*") {
                cursor.pass("*/")?;
                continue;
            }
            let (start, line) = (cursor.place(), cursor.line());
            match cursor.peek() {
                b'"' if !has_slashes && cursor.eat("\"\"\"") => block_text(&mut cursor)?,
                b'"' => cursor.pass_text(&[])?,
                b'\'' if has_slashes => cursor.pass_text(&[])?,
                byte if is_part(byte) => {
                    let is_number = byte.is_ascii_digit();
                    cursor.take(|next| is_part(next) || (is_number && next == b'.'));
                }
                byte if byte.is_ascii_punctuation() => cursor.bump(1),
                _ => return Err(Reason::UnknownForm),
            }
            all.push(Word {
                text: cursor.since(start),
                line,
            });
        }
    }

    /// The next word. It is empty at the end.
    pub(super) fn peek(&self) -> Word<'a> {
        self.peek_at(0)
    }

    pub(super) fn peek_at(&self, ahead: usize) -> Word<'a> {
        let end = Word { text: "", line: 0 };
        self.all.get(self.at + ahead).copied().unwrap_or(end)
    }

    pub(super) fn is_end(&self) -> bool {
        self.at >= self.all.len()
    }

    pub(super) fn next(&mut self) -> Word<'a> {
        let word = self.peek();
        self.at += 1;
        word
    }

    pub(super) fn eat(&mut self, text: &str) -> bool {
        let is_next = self.peek().text == text;
        self.at += usize::from(is_next);
        is_next
    }

    pub(super) fn expect(&mut self, text: &str) -> Result<(), Reason> {
        self.eat(text).then_some(()).ok_or(Reason::UnknownForm)
    }

    /// The next word, which has to be a name.
    pub(super) fn name(&mut self) -> Result<Word<'a>, Reason> {
        let word = self.next();
        let first = word.text.bytes().next().unwrap_or(0);
        let is_name = is_part(first) && !first.is_ascii_digit();
        is_name.then_some(word).ok_or(Reason::UnknownForm)
    }

    /// Moves over a group in brackets, if one is next, and gives its words.
    pub(super) fn group(&mut self) -> Result<&[Word<'a>], Reason> {
        let start = self.at;
        let mut depth = 0_u32;
        loop {
            match self.peek().text {
                "(" | "[" | "{" => depth += 1,
                ")" | "]" | "}" if depth > 0 => {
                    depth -= 1;
                    if depth == 0 {
                        self.at += 1;
                        return Ok(&self.all[start..self.at]);
                    }
                }
                "" if depth > 0 => return Err(Reason::UnknownForm),
                _ if depth == 0 => return Ok(&[]),
                _ => {}
            }
            self.at += 1;
        }
    }

    /// Moves behind the next `;` that stands in no group.
    pub(super) fn statement(&mut self) -> Result<(), Reason> {
        while !self.eat(";") {
            if self.is_end() {
                return Err(Reason::UnknownForm);
            }
            if self.group()?.is_empty() {
                self.next();
            }
        }
        Ok(())
    }
}

fn is_part(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Moves behind the `"""` that ends a text. `\"""` does not end it.
fn block_text(cursor: &mut Cursor<'_>) -> Result<(), Reason> {
    while !cursor.eat("\"\"\"") {
        if cursor.is_end() {
            return Err(Reason::UnknownForm);
        }
        let is_escaped = cursor.eat("\\\"\"\"");
        cursor.bump(usize::from(!is_escaped));
    }
    Ok(())
}
