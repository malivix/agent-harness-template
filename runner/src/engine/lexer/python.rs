//! The lexer for Python.
//!
//! It is one loop with two short stacks and no recursion: [`Lexer::open`] holds the brackets, in
//! which a line break ends nothing, and [`Lexer::frames`] holds the f-strings and their holes,
//! which decide whether the next bytes are text or code. Both follow the partners that the
//! scanner finds, so that a wrong bracket cannot make the three disagree.

use super::super::Fuel;
use super::super::answer::Reason;
use super::super::facts::{Operator, SourceLanguage, TokenKind, Tokens};
use super::Scanner;

/// Words that Python reserves only in some places. The tree reader knows them by these numbers.
const SOFT_WORDS: &[&str] = &["match", "case", "type", "_", "lazy"];

/// See [`tokens`](super::tokens).
pub(super) fn tokens(text: &[u8], fuel: &mut Fuel, into: &mut Tokens) -> Result<(), Reason> {
    let mut scanner = Scanner::new(SourceLanguage::Python, text, SOFT_WORDS, fuel, into)?;
    // The check for UTF-8 takes at least 8 bytes at a time.
    scanner.fuel().draw(text.len() as u64 / 8)?;
    let is_text = std::str::from_utf8(text).is_ok() && !text.contains(&0);
    if !is_text || names_other_encoding(scanner.rest()) {
        return Err(Reason::NotText);
    }
    let mut lexer = Lexer {
        text,
        scanner,
        line: Line::Start,
        indents: vec![Indent::default()],
        open: Vec::new(),
        frames: Vec::new(),
    };
    while let Some(byte) = lexer.scanner.peek() {
        match lexer.frames.last() {
            Some(&frame) if frame.mode != Mode::Code => lexer.piece(frame)?,
            _ => lexer.code(byte)?,
        }
    }
    lexer.finish()
}

/// What the current line holds so far.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Line {
    /// Nothing: its indentation comes next.
    Start,
    /// Spaces or a comment. Such a line has no end and no indentation.
    Blank,
    /// A token.
    Code,
}

/// The width of an indentation, once with a tab up to the next multiple of 8 and once with a tab
/// as one space. When the two do not agree, the depth depends on the reader, and Python refuses.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Indent {
    wide: usize,
    narrow: usize,
}

/// The quote that ends a text.
#[derive(Clone, Copy)]
struct Quote {
    byte: u8,
    is_long: bool,
    /// A backslash stands for itself.
    is_raw: bool,
}

/// What a quote starts.
#[derive(Clone, Copy)]
enum Start {
    Whole,
    /// With holes for code.
    Template,
}

/// What the bytes inside of an f-string are.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Text up to a hole or the end.
    Text,
    /// Code in a hole.
    Code,
    /// The format after the colon of a hole.
    Format,
}

#[derive(Clone, Copy)]
struct Frame {
    mode: Mode,
    quote: Quote,
    /// The start of the f-string for `Text`, else the bracket of the hole.
    token: u32,
}

struct Lexer<'a> {
    text: &'a [u8],
    scanner: Scanner<'a>,
    line: Line,
    /// The open blocks. The first one is the file.
    indents: Vec<Indent>,
    /// The tokens of the open brackets, those of holes among them.
    open: Vec<u32>,
    frames: Vec<Frame>,
}

impl Lexer<'_> {
    /// Reads one token, comment or space of code.
    fn code(&mut self, byte: u8) -> Result<(), Reason> {
        if self.line == Line::Start {
            return self.indent();
        }
        let start = self.scanner.place();
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | 0x80.. => self.word(start),
            b' ' | b'\t' | 0x0c => self.scanner.bump(1),
            b'\n' | b'\r' => self.line_break(start),
            b'0'..=b'9' => self.number(start),
            b'"' | b'\'' => self.quoted(start),
            b',' => self.sign(Operator::Comma),
            b'.' => match self.scanner.ahead(1) {
                Some(b'0'..=b'9') => self.number(start),
                Some(b'.') => self.operator(),
                _ => self.sign(Operator::Dot),
            },
            b':' if self.is_hole_open() => {
                self.sign(Operator::Colon)?;
                self.start_format();
                Ok(())
            }
            b'#' => {
                self.scanner.take_while(|next| !is_break(next))?;
                self.scanner.comment(start);
                Ok(())
            }
            b'\\' => match self.break_length(1) {
                0 => self.scanner.unknown_byte(),
                length => self.scanner.bump(1 + length),
            },
            _ => self.operator(),
        }
    }

    /// The bytes of the line break `offset` places from here, or 0 when none is there.
    fn break_length(&self, offset: usize) -> usize {
        match (self.scanner.ahead(offset), self.scanner.ahead(offset + 1)) {
            (Some(b'\r'), Some(b'\n')) => 2,
            (Some(b'\r' | b'\n'), _) => 1,
            _ => 0,
        }
    }

    fn line_break(&mut self, start: u32) -> Result<(), Reason> {
        self.scanner.bump(self.break_length(0))?;
        if self.open.is_empty() {
            if self.line == Line::Code {
                self.scanner.emit(TokenKind::LineEnd, 0, start)?;
            }
            self.line = Line::Start;
        }
        Ok(())
    }

    /// Reads the spaces at the start of a line and opens or closes blocks.
    fn indent(&mut self) -> Result<(), Reason> {
        let mut width = Indent::default();
        // A backslash joins lines, and then the first line with spaces gives the width.
        let mut joined = Indent::default();
        loop {
            match self.scanner.peek() {
                Some(b' ') => {
                    let count = self.scanner.take_while(|byte| byte == b' ')?;
                    width.wide += count;
                    width.narrow += count;
                }
                Some(b'\t') => {
                    self.scanner.bump(1)?;
                    width.wide = (width.wide / 8 + 1) * 8;
                    width.narrow += 1;
                }
                Some(0x0c) => {
                    self.scanner.bump(1)?;
                    width = Indent::default();
                }
                Some(b'\\') if self.break_length(1) > 0 => {
                    self.scanner.bump(1 + self.break_length(1))?;
                    if joined.wide == 0 {
                        joined = width;
                    }
                }
                Some(b'#' | b'\r' | b'\n') | None => {
                    self.line = Line::Blank;
                    return Ok(());
                }
                Some(_) => break,
            }
        }
        self.line = Line::Code;
        self.set_indent(if joined.wide == 0 { width } else { joined })
    }

    /// Opens or closes blocks for a line with this width.
    ///
    /// A width that is not clear opens one block more than a colon can ask for, and the tree
    /// reader makes a gap of that one. It is not clear when going back ends between two depths,
    /// or when tabs and spaces do not agree.
    fn set_indent(&mut self, width: Indent) -> Result<(), Reason> {
        while self.indents.len() > 1 && self.innermost().wide > width.wide {
            self.indents.pop();
            self.write_empty(TokenKind::Dedent)?;
        }
        let around = self.innermost();
        let is_deeper = width.wide > around.wide;
        let is_clear = if is_deeper {
            width.narrow > around.narrow
        } else {
            width.narrow == around.narrow
        };
        for _ in 0..u8::from(is_deeper) + u8::from(!is_clear) {
            self.indents.push(width);
            self.write_empty(TokenKind::Indent)?;
        }
        Ok(())
    }

    fn write_empty(&mut self, kind: TokenKind) -> Result<(), Reason> {
        let here = self.scanner.place();
        self.scanner.emit(kind, 0, here)
    }

    fn innermost(&self) -> Indent {
        self.indents.last().copied().unwrap_or_default()
    }

    /// Reads a name, a keyword or the letters before a text.
    fn word(&mut self, start: u32) -> Result<(), Reason> {
        let count = self.scanner.take_while(is_word)?;
        match self.scanner.peek() {
            Some(b'"' | b'\'') if count <= 2 => {
                return match prefix(self.text_from(start)) {
                    Some(Start::Template) => self.template(start),
                    Some(Start::Whole) => self.quoted(start),
                    None => self.scanner.word(start),
                };
            }
            Some(0x80..) => {
                self.scanner
                    .take_while(|byte| is_word(byte) || byte >= 0x80)?;
                let word = std::str::from_utf8(self.text_from(start)).unwrap_or_default();
                if !word.chars().all(is_in_name) {
                    self.scanner.gap(start, Reason::UnknownForm);
                    return Ok(());
                }
            }
            _ => {}
        }
        self.scanner.word(start)
    }

    fn text_from(&self, start: u32) -> &[u8] {
        let end = self.scanner.place() as usize;
        self.text.get(start as usize..end).unwrap_or_default()
    }

    /// Reads a number. What follows it can be a keyword, as in `1if x else 2`.
    fn number(&mut self, start: u32) -> Result<(), Reason> {
        let letter = self.scanner.ahead(1).map(|byte| byte | 0x20);
        if self.scanner.peek() == Some(b'0') && matches!(letter, Some(b'x' | b'o' | b'b')) {
            self.scanner.bump(2)?;
            let is_hex = letter == Some(b'x');
            self.scanner.take_while(|byte| {
                byte == b'_' || byte.is_ascii_digit() || (is_hex && byte.is_ascii_hexdigit())
            })?;
            return self.scanner.emit(TokenKind::Number, 0, start);
        }
        self.scanner.take_while(is_digit)?;
        if self.scanner.peek() == Some(b'.') {
            self.scanner.bump(1)?;
            self.scanner.take_while(is_digit)?;
        }
        if matches!(self.scanner.peek(), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(self.scanner.ahead(1), Some(b'+' | b'-')));
            if self.scanner.ahead(1 + sign).is_some_and(is_digit) {
                self.scanner.bump(1 + sign)?;
                self.scanner.take_while(is_digit)?;
            }
        }
        if matches!(self.scanner.peek(), Some(b'j' | b'J')) {
            self.scanner.bump(1)?;
        }
        if is_old_octal(self.text_from(start)) {
            self.scanner.gap(start, Reason::UnknownForm);
            return Ok(());
        }
        self.scanner.emit(TokenKind::Number, 0, start)
    }

    /// Writes an operator of one byte, where the longest one would be wrong or slow to find.
    fn sign(&mut self, operator: Operator) -> Result<(), Reason> {
        let start = self.scanner.place();
        self.scanner.bump(1)?;
        self.scanner
            .emit(TokenKind::Operator, operator.code(), start)
    }

    fn operator(&mut self) -> Result<(), Reason> {
        let token = self.next_token();
        let Some(operator) = self.scanner.operator()? else {
            return self.scanner.unknown_byte();
        };
        if operator.closed_by().is_some() {
            self.open.push(token);
        } else if operator.is_closing() {
            let mate = self.scanner.tokens().mate.get(token as usize);
            // Without a partner nothing closes.
            self.close(mate.copied().unwrap_or(Tokens::NONE));
        }
        Ok(())
    }

    fn next_token(&self) -> u32 {
        u32::try_from(self.scanner.tokens().len()).unwrap_or(u32::MAX)
    }

    /// Forgets the brackets and f-strings from this token on. Each is taken off once.
    fn close(&mut self, token: u32) {
        while self.open.last().is_some_and(|&open| open >= token) {
            self.open.pop();
        }
        while self.frames.last().is_some_and(|frame| frame.token >= token) {
            self.frames.pop();
        }
    }

    /// True in a hole of an f-string, outside of the brackets in it.
    fn is_hole_open(&self) -> bool {
        let hole = self.frames.last().map(|frame| frame.token);
        hole.is_some() && hole.as_ref() == self.open.last()
    }

    fn start_format(&mut self) {
        if let Some(&hole) = self.frames.last() {
            let mode = Mode::Format;
            self.frames.push(Frame { mode, ..hole });
        }
    }

    /// Moves over the first quote. The letters before it began at `start`.
    fn quote(&mut self, start: u32) -> Result<Quote, Reason> {
        let is_raw = self.text_from(start).iter().any(|byte| byte | 0x20 == b'r');
        let byte = self.scanner.peek().unwrap_or(b'"');
        let is_long = self.scanner.ahead(1) == Some(byte) && self.scanner.ahead(2) == Some(byte);
        self.scanner.bump(if is_long { 3 } else { 1 })?;
        Ok(Quote {
            byte,
            is_long,
            is_raw,
        })
    }

    /// Reads a text without holes. One without an end is a gap up to the end of its line, or of
    /// the file when it can have several lines.
    fn quoted(&mut self, start: u32) -> Result<(), Reason> {
        let quote = self.quote(start)?;
        loop {
            self.scanner.take_while(|byte| !quote.stops(byte))?;
            match self.scanner.peek() {
                Some(b'\\') => self.escape()?,
                Some(byte) if byte == quote.byte => {
                    if self.end_quote(quote)? {
                        return self.scanner.emit(TokenKind::Text, 0, start);
                    }
                }
                _ => {
                    self.scanner.gap(start, Reason::UnknownForm);
                    return Ok(());
                }
            }
        }
    }

    /// Moves over a backslash and what it hides. In a raw text it hides a quote as well.
    fn escape(&mut self) -> Result<(), Reason> {
        let hidden = self.break_length(1).max(1);
        self.scanner.bump(1 + hidden)
    }

    /// Moves over the last quote, or over one that is a part of a long text.
    fn end_quote(&mut self, quote: Quote) -> Result<bool, Reason> {
        let byte = Some(quote.byte);
        if !quote.is_long {
            self.scanner.bump(1)?;
            return Ok(true);
        }
        let is_end = self.scanner.ahead(1) == byte && self.scanner.ahead(2) == byte;
        self.scanner.bump(if is_end { 3 } else { 1 })?;
        Ok(is_end)
    }

    fn template(&mut self, start: u32) -> Result<(), Reason> {
        let quote = self.quote(start)?;
        let token = self.next_token();
        self.scanner.open_template(start)?;
        self.frames.push(Frame {
            mode: Mode::Text,
            quote,
            token,
        });
        Ok(())
    }

    /// Reads the text of an f-string or of a format, up to a hole or its end.
    fn piece(&mut self, frame: Frame) -> Result<(), Reason> {
        let quote = frame.quote;
        let is_text = frame.mode == Mode::Text;
        let start = self.scanner.place();
        loop {
            self.scanner
                .take_while(|byte| !quote.stops(byte) && byte != b'{' && byte != b'}')?;
            let next = self.scanner.ahead(1);
            match self.scanner.peek() {
                Some(b'\\') => self.template_escape(quote)?,
                Some(byte @ (b'{' | b'}')) if is_text && next == Some(byte) => {
                    self.scanner.bump(2)?;
                }
                Some(b'{') => {
                    self.end_piece(start)?;
                    return self.open_hole(quote);
                }
                Some(b'}') => {
                    self.end_piece(start)?;
                    if is_text {
                        return self.scanner.unknown_byte();
                    }
                    self.frames.pop();
                    return Ok(());
                }
                Some(byte) if byte == quote.byte => {
                    let end = self.scanner.place();
                    if quote.is_long && !(next == Some(byte) && self.scanner.ahead(2) == next) {
                        self.scanner.bump(1)?;
                        continue;
                    }
                    self.end_piece(start)?;
                    self.end_quote(quote)?;
                    return self.close_template(end);
                }
                // A line break ends a format, and the hole goes on. It cannot end a text.
                _ => {
                    self.end_piece(start)?;
                    self.frames.pop();
                    return Ok(());
                }
            }
        }
    }

    /// A backslash does not hide a hole, and the braces of `\N{DASH}` are none.
    fn template_escape(&mut self, quote: Quote) -> Result<(), Reason> {
        match self.scanner.ahead(1) {
            Some(b'{' | b'}') => self.scanner.bump(1),
            Some(b'N') if !quote.is_raw && self.scanner.ahead(2) == Some(b'{') => {
                self.scanner.bump(3)?;
                self.scanner
                    .take_while(|byte| !quote.stops(byte) && byte != b'}')?;
                let is_end = self.scanner.peek() == Some(b'}');
                self.scanner.bump(usize::from(is_end))
            }
            _ => self.escape(),
        }
    }

    fn end_piece(&mut self, start: u32) -> Result<(), Reason> {
        if self.scanner.place() == start {
            return Ok(());
        }
        self.scanner.emit(TokenKind::Text, 0, start)
    }

    fn open_hole(&mut self, quote: Quote) -> Result<(), Reason> {
        let token = self.next_token();
        self.operator()?;
        self.frames.push(Frame {
            mode: Mode::Code,
            quote,
            token,
        });
        Ok(())
    }

    /// Ends an f-string whose last quote was read. A hole that is still open stays without a
    /// partner, and the tree reader makes a gap of it.
    fn close_template(&mut self, start: u32) -> Result<(), Reason> {
        while let Some(frame) = self.frames.last().copied() {
            self.close(frame.token);
            if frame.mode == Mode::Text {
                break;
            }
        }
        self.scanner.close_template(start)
    }

    fn finish(mut self) -> Result<(), Reason> {
        if self.line == Line::Code {
            self.write_empty(TokenKind::LineEnd)?;
        }
        for _ in 1..self.indents.len() {
            self.write_empty(TokenKind::Dedent)?;
        }
        self.scanner.finish()
    }
}

impl Quote {
    /// True for a byte at which a loop over the text must look closer.
    fn stops(self, byte: u8) -> bool {
        byte == self.byte || byte == b'\\' || (is_break(byte) && !self.is_long)
    }
}

fn is_break(byte: u8) -> bool {
    byte == b'\n' || byte == b'\r'
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

fn is_digit(byte: u8) -> bool {
    byte.is_ascii_digit() || byte == b'_'
}

/// `0755`, which is a number only in Python 2.
fn is_old_octal(number: &[u8]) -> bool {
    number.starts_with(b"0")
        && number.iter().copied().all(is_digit)
        && number.iter().any(|byte| (b'1'..=b'9').contains(byte))
}

/// Close to the rule of Python, whose table the standard library does not have. A rare sign that
/// this refuses by mistake becomes a gap, never another name.
fn is_in_name(letter: char) -> bool {
    letter == '_'
        || letter.is_alphanumeric()
        || matches!(
            letter,
            // Accents and variants, which stand behind another letter.
            '\u{300}'..='\u{36f}'
                | '\u{1dc0}'..='\u{1dff}'
                | '\u{fe00}'..='\u{fe0f}'
                | '\u{fe20}'..='\u{fe2f}'
                | '\u{e0100}'..='\u{e01ef}'
        )
}

/// What the letters before a quote start: a text as a whole, or one with holes. `None` when they
/// are a name.
fn prefix(word: &[u8]) -> Option<Start> {
    let mut lower = [0; 2];
    for (to, from) in lower.iter_mut().zip(word) {
        *to = from.to_ascii_lowercase();
    }
    match &lower {
        b"r\0" | b"b\0" | b"u\0" | b"br" | b"rb" => Some(Start::Whole),
        b"f\0" | b"t\0" | b"fr" | b"rf" | b"tr" | b"rt" => Some(Start::Template),
        _ => None,
    }
}

/// True when a comment in the first two lines names an encoding other than UTF-8 or ASCII, which is
/// a part of it. Then the same
/// bytes are other names.
fn names_other_encoding(text: &[u8]) -> bool {
    let mut lines = text.split(|&byte| byte == b'\n').take(2);
    lines
        .by_ref()
        .map_while(comment_line)
        .find_map(encoding)
        .is_some_and(|name| !is_utf8(name))
}

/// The line without the spaces before it, or `None` when it holds code.
fn comment_line(line: &[u8]) -> Option<&[u8]> {
    let line = line.trim_ascii_start();
    (line.is_empty() || line.starts_with(b"#")).then_some(line)
}

/// The name behind `coding:` or `coding=`.
fn encoding(line: &[u8]) -> Option<&[u8]> {
    let word = b"coding";
    let after = line.windows(word.len() + 1).position(|part| {
        part.starts_with(word) && part.ends_with(b":")
            || part.ends_with(b"=") && part.starts_with(word)
    })?;
    let rest = line[after + word.len() + 1..].trim_ascii_start();
    let is_in = |byte: &u8| is_word(*byte) || *byte == b'-' || *byte == b'.';
    let length = rest.iter().take_while(|byte| is_in(byte)).count();
    (length > 0).then(|| &rest[..length])
}

fn is_utf8(name: &[u8]) -> bool {
    let name = name.to_ascii_lowercase();
    matches!(
        &name[..],
        b"utf8" | b"utf-8" | b"utf_8" | b"ascii" | b"us-ascii"
    ) || name.starts_with(b"utf-8-")
        || name.starts_with(b"utf_8_")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::facts::Keyword;
    use crate::fixture::Random;

    fn read(text: &[u8]) -> Result<Tokens, Reason> {
        let mut into = Tokens::default();
        tokens(text, &mut Fuel::for_text(text.len()), &mut into)?;
        Ok(into)
    }

    /// The tokens in one line. What is empty shows as a sign, all others as written.
    fn shown(text: &str) -> String {
        let tokens = read(text.as_bytes()).unwrap();
        let parts = (0..).zip(&tokens.kind).map(|(token, kind)| {
            let written = String::from_utf8_lossy(tokens.text(token, text.as_bytes()));
            match kind {
                TokenKind::LineEnd => "¶".to_owned(),
                TokenKind::Indent => "→".to_owned(),
                TokenKind::Dedent => "←".to_owned(),
                TokenKind::End => "end".to_owned(),
                TokenKind::Keyword => written.to_uppercase(),
                TokenKind::Number => format!("#{written}"),
                TokenKind::Text => format!("«{written}»"),
                TokenKind::Name | TokenKind::Operator => written.into_owned(),
                TokenKind::TemplateStart => format!("⟨{written}"),
                TokenKind::TemplateEnd => format!("{written}⟩"),
                TokenKind::Lifetime | TokenKind::Markup => format!("{kind:?}"),
            }
        });
        parts.collect::<Vec<_>>().join(" ")
    }

    fn gaps(text: &str) -> Vec<&str> {
        let tokens = read(text.as_bytes()).unwrap();
        let spans = tokens.gaps.iter();
        spans
            .map(|gap| &text[gap.start as usize..gap.end as usize])
            .collect()
    }

    #[test]
    fn soft_words_are_names_with_fixed_numbers() {
        let tokens = read(b"_ type case match None").unwrap();
        assert_eq!(tokens.value[..4], [3, 2, 1, 0]);
        assert_eq!(tokens.value[4], Keyword::PyNone.code());
    }

    #[test]
    fn lines_open_and_close_blocks() {
        let cases = [
            (
                "if a:\n  b\n\n   # c\n  if d:\n  \te\nf",
                "IF a : ¶ → b ¶ IF d : ¶ → e ¶ ← ← f ¶ end",
            ),
            ("a\r\n  \r\nb\rc", "a ¶ b ¶ c ¶ end"),
            ("a = (1,\n  2)\n", "a = ( #1 , #2 ) ¶ end"),
            ("a + \\\n   b\n", "a + b ¶ end"),
            ("if a:\n  \\\n b\nc", "IF a : ¶ → b ¶ ← c ¶ end"),
            ("if a:\n   \x0c b\n c\n", "IF a : ¶ → b ¶ c ¶ ← end"),
            ("# only a comment", "end"),
            ("", "end"),
        ];
        for (text, wanted) in cases {
            assert_eq!(shown(text), wanted, "{text:?}");
        }
    }

    #[test]
    fn a_width_that_is_not_clear_opens_a_block_too_many() {
        let cases = [
            // Back to a depth that was never there.
            ("if a:\n    b\n  c\n", "IF a : ¶ → b ¶ ← → c ¶ ← end"),
            // A tab that is 8 spaces wide only for some.
            ("if a:\n        b\n\tc\n", "IF a : ¶ → b ¶ → c ¶ ← ← end"),
            (
                "if a:\n    if b:\n\tc\n",
                "IF a : ¶ → IF b : ¶ → → c ¶ ← ← ← end",
            ),
        ];
        for (text, wanted) in cases {
            assert_eq!(shown(text), wanted, "{text:?}");
        }
    }

    #[test]
    fn numbers_end_where_a_keyword_begins() {
        assert_eq!(
            shown("1if x else 0x1for .5e-3j 1_000.e5 1..real 0b1_0 1else"),
            "#1 IF x ELSE #0x1f OR #.5e-3j #1_000.e5 #1. . real #0b1_0 #1 ELSE ¶ end"
        );
    }

    #[test]
    fn texts_have_their_letters() {
        let long = "\"\"\"a\"b\\\"\"\"\"";
        let text = format!(r#"b'a' Rb"\"" u'' f 'x' bf'' {long}"#);
        let wanted = format!(r#"«b'a'» «Rb"\""» «u''» f «'x'» bf «''» «{long}» ¶ end"#);
        assert_eq!(shown(&text), wanted);
        assert_eq!(
            shown("'a\\\r\nb' 'c\\\nd'"),
            "«'a\\\r\nb'» «'c\\\nd'» ¶ end"
        );
    }

    #[test]
    fn templates_hold_code_and_formats() {
        let cases = [
            (
                r#"f"a{{{b!r:>{c}}}}d""#,
                r#"⟨f" «a{{» { b ! r : «>» { c } } «}}d» "⟩ ¶ end"#,
            ),
            // The same quotes inside, a walrus only in brackets, and a comparison.
            (
                r#"f"{a["k"]}{(b:=1)}{c:=2}{d!=e}{f'{g}'}""#,
                r#"⟨f" { a [ «"k"» ] } { ( b := #1 ) } { c : «=2» } { d != e } { ⟨f' { g } '⟩ } "⟩ ¶ end"#,
            ),
            (r#"f"\N{DASH}\{a}""#, r#"⟨f" «\N{DASH}\» { a } "⟩ ¶ end"#),
            (r#"rf"\N{a}""#, r#"⟨rf" «\N» { a } "⟩ ¶ end"#),
            (
                "t'''{\na # c\n:\n}'''\nb",
                "⟨t''' { a : «\n» } '''⟩ ¶ b ¶ end",
            ),
            // A line break ends the format of a short one, not the hole.
            ("f'{a:b\n}'", "⟨f' { a : «b» } '⟩ ¶ end"),
        ];
        for (text, wanted) in cases {
            assert_eq!(shown(text), wanted, "{text:?}");
        }
    }

    #[test]
    fn what_is_wrong_is_a_gap() {
        assert_eq!(gaps("a = 'b\nc = 1"), ["'b"]);
        assert_eq!(gaps("a = '''b\nc = 1"), ["'''b\nc = 1"]);
        assert_eq!(gaps("a = 'b\rc"), ["'b"]);
        assert_eq!(gaps("a $ b ? 0755 \\ c"), ["$", "?", "0755", "\\"]);
        assert_eq!(gaps("“a” = \u{a0}b"), ["“a”", "\u{a0}b"]);
        assert_eq!(gaps("f'}'"), ["}"]);
        assert_eq!(gaps("höhe = 蟒 + x\u{e0100}"), [""; 0]);
    }

    #[test]
    fn a_template_without_an_end_has_no_partner() {
        let is_alone = |text: &str| {
            let tokens = read(text.as_bytes()).unwrap();
            let mut kinds = tokens.kind.iter();
            let start = kinds.position(|&kind| kind == TokenKind::TemplateStart);
            tokens.mate[start.unwrap()] == Tokens::NONE
        };
        assert!(is_alone("f'a\nb"));
        assert!(is_alone("f'{a"));
        assert!(is_alone("(f'{a) + b"));
        assert!(!is_alone("f'{a:'"));
        assert_eq!(shown("f'a\nb"), "⟨f' «a» ¶ b ¶ end");
    }

    #[test]
    fn only_utf8_is_text() {
        let refused: [&[u8]; 5] = [
            b"a = '\xff'",
            b"a = '\0'",
            b"# -*- coding: latin-1 -*-\na = 1",
            b"\n# vim: set fileencoding=cp1252 :\na = 1",
            b"#!/bin/python\r\n#coding:koi8-r\r\n",
        ];
        for text in refused {
            assert_eq!(read(text).err(), Some(Reason::NotText), "{text:?}");
        }
        let taken: [&[u8]; 9] = [
            b"# -*- coding: ascii -*-\nx = 1",
            b"# coding: US-ASCII\nx = 1",
            b"# -*- coding: utf-8 -*-\n",
            b"# coding=UTF8\n",
            b"# coding: utf-8-unix\n",
            b"a = 1\n# coding: latin-1\n",
            b"\n\n# coding: latin-1\n",
            b"\xef\xbb\xbfa = 1",
            b"# coding: \n# coding of a\n",
        ];
        for text in taken {
            assert_eq!(read(text).err(), None, "{text:?}");
        }
    }

    #[test]
    fn limits_end_in_a_reason() {
        let end = |text: &[u8], steps: u64| {
            tokens(text, &mut Fuel::new(steps), &mut Tokens::default()).err()
        };
        let many = b"a,".repeat(1_000_001);
        assert_eq!(end(&many, u64::MAX), Some(Reason::TooLarge));
        let large = vec![b'#'; (8 << 20) + 1];
        assert_eq!(end(&large, u64::MAX), Some(Reason::TooLarge));
        assert_eq!(end(b"a = b + c", 15), Some(Reason::OutOfFuel));
    }

    /// Every byte is in one token, comment or gap, or is a space, also in broken text.
    #[test]
    fn any_text_comes_back_byte_for_byte() {
        let pieces = [
            "a", " ", "\n", "\n  ", "\n\t", "\r", "\\", "\\\n", "'", "\"", "'''", "f'", "rf\"\"\"",
            "{", "}", "{{", "(", ")", "[", "]", ":", "!", "=", "#", "1.", "0x", "e5", "é",
            "\u{a0}", "$", "\\N{", "if", "\x0c",
        ];
        let mut random = Random::new(41);
        for _ in 0..20_000 {
            let length = random.below(30);
            let text: String = (0..length)
                .map(|_| *random.pick(&pieces).unwrap())
                .collect();
            let tokens = read(text.as_bytes()).unwrap();
            let own = tokens.start.iter().copied().zip(tokens.end.iter().copied());
            let mut spans: Vec<(u32, u32)> = own.collect();
            spans.extend(tokens.comments.iter().map(|one| (one.start, one.end)));
            spans.extend(tokens.gaps.iter().map(|one| (one.start, one.end)));
            spans.sort_unstable();
            spans.push((u32::try_from(text.len()).unwrap(), 0));
            let mut place = 0;
            for (start, end) in spans {
                assert!(start >= place, "{text:?}");
                let between = &text[place as usize..start as usize];
                let is_space = |letter: char| " \t\x0c\r\n\\".contains(letter);
                assert!(between.chars().all(is_space), "{text:?}: {between:?}");
                place = end;
            }
            let count = |wanted| tokens.kind.iter().filter(|&&kind| kind == wanted).count();
            assert_eq!(count(TokenKind::Indent), count(TokenKind::Dedent));
        }
    }

    #[test]
    fn twice_the_text_costs_twice_the_steps() {
        let long = "x".repeat(50);
        let pieces = [
            "([{",
            ")]}",
            "f'{",
            "f'{f\"{",
            "}'",
            "'a",
            "'''",
            "# x\n",
            "ab ",
            "a,",
            "(]",
            "\\\n",
            "if a:\n b\n",
            "if a:\n\tb\n        c\n",
            "f'''{a:{",
            "\r",
            "{x:=",
            &long,
        ];
        for piece in pieces {
            let steps = |count: usize| {
                let text = piece.repeat(count);
                let mut fuel = Fuel::for_text(text.len());
                tokens(text.as_bytes(), &mut fuel, &mut Tokens::default()).unwrap();
                fuel.spent()
            };
            let (once, twice) = (steps(10_000), steps(20_000));
            assert!(twice * 10 <= once * 22, "{piece}: {once} {twice}");
        }
    }
}
