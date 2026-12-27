//! From places in a file to the numbers of their texts.

use std::borrow::Cow;
use std::fmt::Write as _;

use super::super::answer::Reason;
use super::super::facts::{FileText, NameId, Operator, TokenKind, TokenSpan, Tokens};
use super::super::{Fuel, NameTable};

/// Gives the texts of one file their numbers. A name is looked up in the table once per file, and
/// not once per place.
#[derive(Debug)]
pub(in crate::engine) struct Texts<'a> {
    file: &'a FileText<'a>,
    table: &'a mut NameTable,
    /// By the numbers of `Tokens::names`.
    known: Vec<Option<NameId>>,
    buffer: String,
    /// Written parts can lie inside each other, such as the receivers of `a.b.c.d`. The fuel keeps
    /// the sum of their lengths linear.
    fuel: Fuel,
}

/// The most bytes that are kept of a text that nobody compares as a whole.
const SHOWN_BYTES: usize = 256;

impl<'a> Texts<'a> {
    pub(in crate::engine) fn new(file: &'a FileText<'a>, table: &'a mut NameTable) -> Self {
        Self {
            file,
            table,
            known: vec![None; file.tokens.names.len() as usize],
            buffer: String::new(),
            fuel: Fuel::for_tree(file.tokens.len()),
        }
    }

    /// The table, for a unit.
    pub(in crate::engine) fn table(&mut self) -> &mut NameTable {
        self.table
    }

    /// The name with this number in `Tokens::names`.
    pub(in crate::engine) fn name(&mut self, number: u32) -> Result<NameId, Reason> {
        if let Some(&Some(known)) = self.known.get(number as usize) {
            return Ok(known);
        }
        let text = self.file.tokens.names.text(number, self.file.text);
        let name = self.table.add(&readable(text))?;
        if let Some(known) = self.known.get_mut(number as usize) {
            *known = Some(name);
        }
        Ok(name)
    }

    /// The text of a token. The mark of `r#type` is no part of the name.
    pub(in crate::engine) fn token(&mut self, token: u32) -> Result<NameId, Reason> {
        let tokens = self.file.tokens;
        let index = token as usize;
        if tokens.kind.get(index) == Some(&TokenKind::Name) {
            return self.name(tokens.value[index]);
        }
        self.table
            .add(&readable(tokens.text(token, self.file.text)))
    }

    /// The name of an item, a function or a member that starts at `token`. A computed one, such as
    /// `[Symbol.iterator]`, and that of an `impl` for `[u8; 4]` reach to the end of the bracket.
    pub(in crate::engine) fn declared(&mut self, token: u32) -> Result<NameId, Reason> {
        let last = self.file.tokens.mate.get(token as usize);
        match last {
            Some(&last) if last != Tokens::NONE && last > token => {
                self.written(TokenSpan { first: token, last })
            }
            _ => self.token(token),
        }
    }

    /// The names at `tokens`, joined.
    pub(in crate::engine) fn joined(
        &mut self,
        tokens: &[u32],
        with: &str,
    ) -> Result<NameId, Reason> {
        if let &[token] = tokens {
            return self.token(token);
        }
        self.buffer.clear();
        for (index, &token) in tokens.iter().enumerate() {
            if index > 0 {
                self.buffer.push_str(with);
            }
            self.buffer.push_str(&readable(self.bytes(token)));
        }
        self.table.add(&self.buffer)
    }

    /// The path in the quotes of an import.
    pub(in crate::engine) fn unquoted(&mut self, token: u32) -> Result<NameId, Reason> {
        let bytes = self.bytes(token);
        let inside = match bytes {
            [b'"' | b'\'' | b'`', inside @ .., b'"' | b'\'' | b'`'] => inside,
            _ => bytes,
        };
        self.table.add(&readable(inside))
    }

    /// A literal as written, cut after 256 bytes. A text with code inside goes to its end.
    pub(in crate::engine) fn literal(&mut self, token: u32) -> Result<NameId, Reason> {
        let tokens = self.file.tokens;
        let index = token as usize;
        let mut bytes = self.bytes(token);
        if tokens.kind.get(index) == Some(&TokenKind::TemplateStart)
            && let Some(&end) = tokens.end.get(tokens.mate[index] as usize)
        {
            let whole = tokens.start[index] as usize..end as usize;
            bytes = self.file.text.get(whole).unwrap_or(bytes);
        }
        self.table.add(&readable(shown(bytes)))
    }

    /// A part of the file with single spaces and without comments. A break beside a bracket is
    /// left out, so a list that was put on several lines has the same text. The `=` of a last
    /// `>=` is left out too: only the `>` ends a type, as in `let a: B<C>= d`.
    ///
    /// # Errors
    ///
    /// As [`NameTable::add`], or [`Reason::OutOfFuel`] when the parts of a file overlap so often
    /// that writing them would not be linear.
    pub(in crate::engine) fn written(&mut self, span: TokenSpan) -> Result<NameId, Reason> {
        self.write(span, usize::MAX)
    }

    /// As [`Texts::written`], but cut after 256 bytes. It ends with a mark then.
    pub(in crate::engine) fn shortened(&mut self, span: TokenSpan) -> Result<NameId, Reason> {
        self.write(span, SHOWN_BYTES)
    }

    fn write(&mut self, span: TokenSpan, most: usize) -> Result<NameId, Reason> {
        if span.first == span.last {
            self.fuel.draw(1)?;
            return if self.bytes(span.first).len() > most {
                self.literal(span.first)
            } else {
                self.token(span.first)
            };
        }
        self.buffer.clear();
        let tokens = self.file.tokens;
        let mut end = None;
        for token in span.first..=span.last {
            self.fuel.draw(1)?;
            let mut bytes = self.bytes(token);
            if token == span.last && matches!(bytes, b">=" | b">>=" | b">>>=") {
                bytes = &bytes[..bytes.len() - 1];
            }
            if bytes.is_empty() {
                continue;
            }
            let start = tokens.start[token as usize];
            let is_apart = end.is_some_and(|end| end < start);
            end = Some(tokens.end[token as usize]);
            if is_apart && !self.is_beside_bracket(token) {
                self.buffer.push(' ');
            }
            if self.buffer.len().saturating_add(bytes.len()) > most {
                self.buffer.push_str(&readable(shown(bytes)));
                self.buffer.truncate(self.buffer.floor_char_boundary(most));
                self.buffer.push('…');
                break;
            }
            self.buffer.push_str(&readable(bytes));
        }
        self.table.add(&self.buffer)
    }

    /// True behind an opening bracket and before a closing one.
    fn is_beside_bracket(&self, token: u32) -> bool {
        let operator = |place: u32| {
            let index = place as usize;
            let kind = self.file.tokens.kind.get(index)?;
            let value = self.file.tokens.value.get(index)?;
            (*kind == TokenKind::Operator).then(|| Operator::from_code(*value))?
        };
        let before = token.checked_sub(1).and_then(operator);
        before.is_some_and(|before| before.closed_by().is_some())
            || operator(token).is_some_and(Operator::is_closing)
    }

    fn bytes(&self, token: u32) -> &'a [u8] {
        self.file.tokens.text(token, self.file.text)
    }
}

/// The first bytes, without a part of a letter.
fn shown(bytes: &[u8]) -> &[u8] {
    if bytes.len() <= SHOWN_BYTES {
        return bytes;
    }
    let is_inside = |at: usize| bytes[at] & 0b1100_0000 == 0b1000_0000;
    // A letter has at most four bytes. Other bytes are cut where they are.
    let cut = (SHOWN_BYTES - 3..=SHOWN_BYTES).rev();
    let cut = cut.into_iter().find(|&at| !is_inside(at));
    &bytes[..cut.unwrap_or(SHOWN_BYTES)]
}

/// The text, with bytes that are not UTF-8 in the form `\xff`. Two different texts with such
/// bytes so stay different.
fn readable(bytes: &[u8]) -> Cow<'_, str> {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return Cow::Borrowed(text);
    }
    let mut text = String::with_capacity(bytes.len() + 8);
    for chunk in bytes.utf8_chunks() {
        text.push_str(chunk.valid());
        for byte in chunk.invalid() {
            // Writing to a `String` cannot fail.
            if write!(text, "\\x{byte:02x}").is_err() {
                break;
            }
        }
    }
    Cow::Owned(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_text_is_cut_between_letters() {
        let text = format!("{}é", "a".repeat(255));
        assert_eq!(shown(text.as_bytes()).len(), 255);
        assert_eq!(shown(&text.as_bytes()[1..]).len(), 256);
        assert_eq!(shown(&[0x80; 300]).len(), 256);
    }

    #[test]
    fn bytes_that_are_no_text_stay_different() {
        assert_eq!(readable(b"a\xffb"), "a\\xffb");
        assert_ne!(readable(b"\xfe"), readable(b"\xff"));
    }
}
