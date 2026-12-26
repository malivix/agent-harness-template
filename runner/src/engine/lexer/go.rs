//! The lexer for Go.
//!
//! Go ends a statement at a line break when the last token before it can end one. This lexer
//! writes a [`TokenKind::LineEnd`] there. It is empty and stands before the break, and before a
//! comment in front of it, so it is on the line that it ends.

use super::super::Fuel;
use super::super::answer::Reason;
use super::super::facts::{Keyword, Operator, SourceLanguage, TokenKind, Tokens};
use super::Scanner;

/// Words that the tree reader asks for by their number. `tree/go/words.rs` has the numbers.
const WORDS: &[&str] = &[
    "_",
    "assert",
    "require",
    "Equal",
    "NotEqual",
    "EqualValues",
    "EqualError",
    "ErrorContains",
    "Exactly",
    "Contains",
    "Len",
    "JSONEq",
];

/// See [`tokens`](super::tokens).
pub(super) fn tokens(text: &[u8], fuel: &mut Fuel, into: &mut Tokens) -> Result<(), Reason> {
    let mut scanner = Scanner::new(SourceLanguage::Go, text, WORDS, fuel, into)?;
    scanner.fuel().draw(text.len() as u64)?;
    // Go allows no other encoding, and each later step may rely on it.
    let Ok(text) = std::str::from_utf8(text) else {
        return Err(Reason::NotText);
    };
    let mut lexer = Lexer {
        scanner,
        text,
        can_end: false,
    };
    while let Some(byte) = lexer.scanner.peek() {
        lexer.next(byte)?;
    }
    lexer.line_end()?;
    lexer.scanner.finish()
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Digits {
    Decimal,
    Hex,
}

struct Lexer<'a> {
    scanner: Scanner<'a>,
    text: &'a str,
    /// The last token can end a statement, and no line break came since.
    can_end: bool,
}

impl Lexer<'_> {
    fn next(&mut self, byte: u8) -> Result<(), Reason> {
        let start = self.scanner.place();
        match byte {
            b' ' | b'\t' | b'\r' => {
                self.scanner
                    .take_while(|next| matches!(next, b' ' | b'\t' | b'\r'))?;
                Ok(())
            }
            b'\n' => {
                self.line_end()?;
                self.scanner.bump(1)
            }
            b'a'..=b'z' | b'A'..=b'Z' | b'_' => self.word(start),
            b'0'..=b'9' => self.number(start),
            b'.' if self
                .scanner
                .ahead(1)
                .is_some_and(|next| next.is_ascii_digit()) =>
            {
                self.number(start)
            }
            b'"' | b'\'' => self.quoted(byte, start),
            b'`' => self.raw_text(start),
            b'/' if self.scanner.ahead(1) == Some(b'/') => {
                self.line_end()?;
                self.scanner.skip_line()?;
                self.scanner.comment(start);
                Ok(())
            }
            b'/' if self.scanner.ahead(1) == Some(b'*') => self.block_comment(start),
            128.. => self.sign_or_word(start),
            _ => self.operator(),
        }
    }

    /// Ends the statement here when the last token can end one.
    fn line_end(&mut self) -> Result<(), Reason> {
        if !self.can_end {
            return Ok(());
        }
        self.can_end = false;
        let place = self.scanner.place();
        self.scanner.emit(TokenKind::LineEnd, 0, place)
    }

    fn word(&mut self, start: u32) -> Result<(), Reason> {
        loop {
            self.scanner
                .take_while(|next| next.is_ascii_alphanumeric() || next == b'_')?;
            match self.letter() {
                Some(length) => self.scanner.bump(length)?,
                None => break,
            }
        }
        self.scanner.word(start)?;
        let tokens = self.scanner.tokens();
        self.can_end = match (tokens.kind.last(), tokens.value.last()) {
            (Some(TokenKind::Keyword), Some(&code)) => [
                Keyword::Return,
                Keyword::Break,
                Keyword::Continue,
                Keyword::Fallthrough,
            ]
            .iter()
            .any(|keyword| keyword.code() == code),
            _ => true,
        };
        Ok(())
    }

    /// The length of the letter or digit here when it is not ASCII.
    fn letter(&self) -> Option<usize> {
        self.scanner.peek().filter(|byte| !byte.is_ascii())?;
        let sign = self.sign()?;
        (sign.is_alphabetic() || sign.is_numeric()).then(|| sign.len_utf8())
    }

    /// The character here.
    fn sign(&self) -> Option<char> {
        let rest = self.text.get(self.scanner.place() as usize..)?;
        rest.chars().next()
    }

    fn sign_or_word(&mut self, start: u32) -> Result<(), Reason> {
        match self.sign() {
            Some(sign) if sign.is_alphabetic() => self.word(start),
            sign => {
                self.scanner.bump(sign.map_or(1, char::len_utf8))?;
                self.scanner.gap(start, Reason::UnknownForm);
                Ok(())
            }
        }
    }

    fn number(&mut self, start: u32) -> Result<(), Reason> {
        let is_hex = self.has_base(b'x');
        if is_hex || self.has_base(b'b') || self.has_base(b'o') {
            self.scanner.bump(2)?;
        }
        let digits = if is_hex { Digits::Hex } else { Digits::Decimal };
        self.digits(digits)?;
        if self.scanner.peek() == Some(b'.') {
            self.scanner.bump(1)?;
            self.digits(digits)?;
        }
        let power = if is_hex { b'p' } else { b'e' };
        if self.scanner.peek().map(|byte| byte | 32) == Some(power) {
            self.scanner.bump(1)?;
            if matches!(self.scanner.peek(), Some(b'+' | b'-')) {
                self.scanner.bump(1)?;
            }
            self.digits(Digits::Decimal)?;
        }
        if self.scanner.peek() == Some(b'i') {
            self.scanner.bump(1)?;
        }
        self.can_end = true;
        self.scanner.emit(TokenKind::Number, 0, start)
    }

    /// True before `0x` when `letter` is `x`, in either case.
    fn has_base(&self, letter: u8) -> bool {
        self.scanner.peek() == Some(b'0')
            && self.scanner.ahead(1).map(|byte| byte | 32) == Some(letter)
    }

    fn digits(&mut self, digits: Digits) -> Result<usize, Reason> {
        let is_hex = digits == Digits::Hex;
        self.scanner.take_while(|next| {
            next.is_ascii_digit() || next == b'_' || (is_hex && next.is_ascii_hexdigit())
        })
    }

    /// `"text"` or `'c'`. A line break ends it even after a backslash, unlike in
    /// [`Scanner::quoted`]: then the text has no end, and the next line is code again.
    fn quoted(&mut self, quote: u8, start: u32) -> Result<(), Reason> {
        self.scanner.bump(1)?;
        loop {
            self.scanner
                .take_while(|next| next != quote && next != b'\\' && next != b'\n')?;
            match self.scanner.peek() {
                Some(b'\\') => {
                    let is_last = matches!(self.scanner.ahead(1), None | Some(b'\n'));
                    self.scanner.bump(if is_last { 1 } else { 2 })?;
                }
                Some(b'\n') | None => {
                    self.open_text(start);
                    return Ok(());
                }
                Some(_) => {
                    self.scanner.bump(1)?;
                    return self.closed_text(start);
                }
            }
        }
    }

    fn raw_text(&mut self, start: u32) -> Result<(), Reason> {
        self.scanner.bump(1)?;
        self.scanner.take_while(|next| next != b'`')?;
        if self.scanner.peek().is_none() {
            self.open_text(start);
            return Ok(());
        }
        self.scanner.bump(1)?;
        self.closed_text(start)
    }

    fn closed_text(&mut self, start: u32) -> Result<(), Reason> {
        self.can_end = true;
        self.scanner.emit(TokenKind::Text, 0, start)
    }

    /// A text without its last quote. The statement can still end behind it.
    fn open_text(&mut self, start: u32) {
        self.can_end = true;
        self.scanner.gap(start, Reason::UnknownForm);
    }

    /// A comment over several lines counts as a line break. The end of the statement stands before
    /// it, so that has to be known before anything is written.
    fn block_comment(&mut self, start: u32) -> Result<(), Reason> {
        if self.can_end && self.has_break_in_comment()? {
            self.line_end()?;
        }
        self.scanner.bump(2)?;
        loop {
            self.scanner.take_while(|next| next != b'*')?;
            if self.scanner.peek().is_none() {
                self.scanner.gap(start, Reason::UnknownForm);
                return Ok(());
            }
            if self.scanner.ahead(1) == Some(b'/') {
                self.scanner.bump(2)?;
                self.scanner.comment(start);
                return Ok(());
            }
            self.scanner.bump(1)?;
        }
    }

    /// Looks through the comment here. False when it has no end: then the rest of the file is a
    /// gap, and the statement ends behind it.
    fn has_break_in_comment(&mut self) -> Result<bool, Reason> {
        let inside = self.scanner.rest().get(2..).unwrap_or_default();
        let end = inside.windows(2).position(|pair| pair == b"*/");
        let inside = inside.get(..end.unwrap_or(inside.len()));
        let inside = inside.unwrap_or_default();
        self.scanner.fuel().draw(inside.len() as u64)?;
        Ok(end.is_some() && inside.contains(&b'\n'))
    }

    fn operator(&mut self) -> Result<(), Reason> {
        let Some(operator) = self.scanner.operator()? else {
            return self.scanner.unknown_byte();
        };
        self.can_end =
            operator.is_closing() || matches!(operator, Operator::Increment | Operator::Decrement);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::facts::{SourceLanguage, TokenKind};
    use crate::fixture::Random;

    fn read(text: &[u8]) -> Result<Tokens, Reason> {
        let (mut into, mut fuel) = (Tokens::default(), Fuel::for_text(text.len()));
        tokens(text, &mut fuel, &mut into)?;
        round_trip(text, &into);
        Ok(into)
    }

    /// The tokens as text, with `;` for the ones that Go puts in. The last one is left out.
    fn words(text: &str) -> Vec<String> {
        let tokens = read(text.as_bytes()).unwrap();
        let count = u32::try_from(tokens.len() - 1).unwrap();
        let word = |token: u32| {
            if tokens.kind[token as usize] == TokenKind::LineEnd {
                return ";".to_owned();
            }
            String::from_utf8_lossy(tokens.text(token, text.as_bytes())).into_owned()
        };
        (0..count).map(word).collect()
    }

    /// Tokens, comments and gaps stand in order, and only spaces are between them.
    fn round_trip(text: &[u8], tokens: &Tokens) {
        let starts = tokens.start.iter().zip(&tokens.end);
        let mut all: Vec<(u32, u32)> = starts.map(|(&start, &end)| (start, end)).collect();
        let comments = tokens.comments.iter();
        all.extend(comments.map(|comment| (comment.start, comment.end)));
        all.extend(tokens.gaps.iter().map(|gap| (gap.start, gap.end)));
        all.sort_unstable();
        let mut place = if text.starts_with(b"\xef\xbb\xbf") {
            3
        } else {
            0
        };
        for (start, end) in all {
            assert!(place <= start, "two tokens share a byte");
            let between = &text[place as usize..start as usize];
            assert!(between.iter().all(|byte| b" \t\r\n".contains(byte)));
            place = end;
        }
        assert_eq!(place as usize, text.len());
    }

    #[test]
    fn a_line_end_stands_only_where_a_statement_can_end() {
        assert_eq!(words("a\n+\nb"), ["a", ";", "+", "b", ";"]);
        assert_eq!(
            words("return\nfoo(\nx)\n}\n\ni++\nif\n"),
            [
                "return", ";", "foo", "(", "x", ")", ";", "}", ";", "i", "++", ";", "if"
            ]
        );
        assert_eq!(
            words("a // c\nb /* c */ + 1"),
            ["a", ";", "b", "+", "1", ";"]
        );
        assert_eq!(words("a /* c\n */ b"), ["a", ";", "b", ";"]);
        assert_eq!(words("a /* c */ /* d */\nb;"), ["a", ";", "b", ";"]);
    }

    #[test]
    fn a_line_end_stands_on_its_own_line() {
        let text = "a // c\nb /*\n*/ c\r\n";
        let tokens = read(text.as_bytes()).unwrap();
        let ends: Vec<u32> = (0..tokens.len())
            .filter(|&token| tokens.kind[token] == TokenKind::LineEnd)
            .map(|token| tokens.line_of(tokens.start[token]))
            .collect();
        assert_eq!(ends, [1, 2, 3]);
    }

    #[test]
    fn numbers_end_where_go_ends_them() {
        let text = "1_000 0x1F 0X.8p-1 1e+5 .5 1.i 0b1 0o7 0x1e+2 a.b 1...";
        assert_eq!(
            words(text),
            [
                "1_000", "0x1F", "0X.8p-1", "1e+5", ".5", "1.i", "0b1", "0o7", "0x1e", "+", "2",
                "a", ".", "b", "1.", ".", "."
            ]
        );
    }

    #[test]
    fn texts_end_at_their_quote() {
        assert_eq!(
            words(r#""a\"b" 'x' '\'' "" "\\" "#),
            [r#""a\"b""#, "'x'", r"'\''", r#""""#, r#""\\""#, ";"]
        );
        assert_eq!(words("`a\\` `b\n\"`"), ["`a\\`", "`b\n\"`", ";"]);
    }

    #[test]
    fn a_text_without_an_end_is_a_gap() {
        for (text, end) in [("\"ab\nc", 3), ("'\\\nc", 2), ("`ab\nc", 5), ("/*/ a", 5)] {
            let tokens = read(text.as_bytes()).unwrap();
            assert_eq!(tokens.gaps.len(), 1, "{text}");
            assert_eq!((tokens.gaps[0].start, tokens.gaps[0].end), (0, end));
            assert_eq!(tokens.gaps[0].reason, Reason::UnknownForm);
        }
    }

    #[test]
    fn letters_of_all_scripts_make_names_and_other_signs_a_gap() {
        assert_eq!(words("größe 世界 x٣"), ["größe", "世界", "x٣", ";"]);
        let tokens = read("a “b” ? \u{feff}".as_bytes()).unwrap();
        assert_eq!(tokens.gaps.len(), 4);
        assert_eq!(tokens.gaps[0].end - tokens.gaps[0].start, 3);
    }

    #[test]
    fn bytes_that_are_not_utf_8_end_the_file() {
        for text in [
            &b"a \xff"[..],
            b"// \xc3",
            b"\"\xe4\"",
            b"\xef\xbb\xbfa\x80",
        ] {
            assert_eq!(read(text).unwrap_err(), Reason::NotText);
        }
        assert_eq!(read("\u{feff}a".as_bytes()).unwrap().start[0], 3);
    }

    #[test]
    fn limits_end_in_a_reason() {
        let run = |text: &[u8], fuel: u64| {
            tokens(text, &mut Fuel::new(fuel), &mut Tokens::default()).unwrap_err()
        };
        assert_eq!(run(&vec![b' '; (8 << 20) + 1], u64::MAX), Reason::TooLarge);
        assert_eq!(run(&b"; ".repeat(2_000_001), u64::MAX), Reason::TooLarge);
        assert_eq!(run(b"a b c d e f", 25), Reason::OutOfFuel);
    }

    /// Four steps for each byte are the limit, and no text comes above it.
    #[test]
    fn twice_the_text_costs_twice_the_steps() {
        let pieces = [
            ";", "a\n", "a/**/\n", "a/*\n*/", "\"\"", "a//\n", "'", "\"\\", "`", "/*", "0x.p+i",
            "世", "\u{feff}", "([{", ")]}", "a.b ", "/", "// x\n",
        ];
        for piece in pieces {
            let steps = |count: usize| {
                let text = piece.repeat(count);
                let mut fuel = Fuel::for_text(text.len());
                super::super::tokens(
                    SourceLanguage::Go,
                    text.as_bytes(),
                    &mut fuel,
                    &mut Tokens::default(),
                )
                .unwrap();
                fuel.spent()
            };
            let (once, twice, four) = (steps(20_000), steps(40_000), steps(80_000));
            assert!(twice * 10 <= once * 22, "{piece}: {once} {twice}");
            assert!(four * 10 <= twice * 22, "{piece}: {twice} {four}");
        }
    }

    #[test]
    fn any_text_comes_back_byte_for_byte() {
        let pieces = [
            "a", "é", "“", " ", "\n", "\r\n", "\r", "\"", "'", "`", "\\", "/*", "*/", "//", "0x",
            "1e", "+", ".", "i", "{", "}", "(", ")", "[", "]", "<-", "&^=", "?", "\0", "return",
        ];
        let mut random = Random::new(13);
        for _ in 0..20_000 {
            let count = random.below(40);
            let text: String = (0..count).map(|_| *random.pick(&pieces).unwrap()).collect();
            read(text.as_bytes()).unwrap();
        }
    }
}
