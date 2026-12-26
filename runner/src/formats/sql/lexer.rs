//! From SQL to tokens.

use super::super::yaml::Cursor;
use crate::engine::answer::Reason;

/// What a token is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Form {
    /// A name or a word of the language.
    Word,
    /// A name in quotes, which is never a word of the language.
    Quoted,
    /// A text, a number or a place for a value.
    Value,
    /// Anything else, one sign each.
    Sign,
    /// A command for `psql`.
    Command,
}

/// A part of a statement.
#[derive(Clone, Copy, Debug)]
pub(super) struct Token<'a> {
    pub(super) form: Form,
    pub(super) text: &'a str,
    pub(super) start: usize,
    pub(super) line: u32,
    pub(super) last_line: u32,
}

impl<'a> Token<'a> {
    /// True for this word of the language, given in small letters.
    pub(super) fn is(&self, word: &str) -> bool {
        self.form == Form::Word && self.text.eq_ignore_ascii_case(word)
    }

    /// The text when it is a word without quotes, else nothing.
    pub(super) fn word(&self) -> &'a str {
        if self.form == Form::Word {
            self.text
        } else {
            ""
        }
    }

    pub(super) fn is_name(&self) -> bool {
        matches!(self.form, Form::Word | Form::Quoted)
    }
}

/// Splits `text`. A `;` is a token, and a command for `psql` is one between two of them.
pub(super) fn tokens(text: &str) -> Result<Vec<Token<'_>>, Reason> {
    let mut lexer = Lexer {
        cursor: Cursor::new(text),
        tokens: Vec::new(),
        statement: 0,
        brackets: 0,
    };
    while lexer.token()? {}
    Ok(lexer.tokens)
}

#[derive(Debug)]
struct Lexer<'a> {
    cursor: Cursor<'a>,
    tokens: Vec<Token<'a>>,
    /// The first token of this statement.
    statement: usize,
    /// Open `[`. In them `:` is a sign and no place.
    brackets: u32,
}

impl Lexer<'_> {
    /// Reads the next token. False at the end.
    fn token(&mut self) -> Result<bool, Reason> {
        self.skip()?;
        if self.cursor.is_end() {
            return Ok(false);
        }
        let (start, line) = (self.cursor.place(), self.cursor.line());
        let form = self.form()?;
        self.push(form, start, line);
        if form == Form::Command {
            let place = self.cursor.place();
            self.end_statement(place);
        } else if self.cursor.since(start) == ";" {
            if self.has_data() {
                self.pass_data();
            }
            self.statement = self.tokens.len();
            self.brackets = 0;
        }
        Ok(true)
    }

    fn form(&mut self) -> Result<Form, Reason> {
        let next = self.cursor.peek_at(1);
        match self.cursor.peek() {
            b'\'' => self.quoted(b'\'', None)?,
            b'e' | b'E' if next == b'\'' => {
                self.cursor.bump(1);
                self.quoted(b'\'', Some(b'\\'))?;
            }
            b'b' | b'B' | b'x' | b'X' | b'n' | b'N' if next == b'\'' => {
                self.cursor.bump(1);
                self.quoted(b'\'', None)?;
            }
            b'"' => {
                self.quoted(b'"', None)?;
                return Ok(Form::Quoted);
            }
            b'`' => {
                self.quoted(b'`', None)?;
                return Ok(Form::Quoted);
            }
            b'$' => return self.dollar(),
            b'\\' => {
                self.cursor.take(|byte| byte != b'\n');
                return Ok(Form::Command);
            }
            b'0'..=b'9' => self.number(),
            b'.' if next.is_ascii_digit() => self.number(),
            b':' if is_start(next) && self.brackets == 0 && !self.follows(":") => {
                self.cursor.bump(1);
                self.cursor.take(is_part);
            }
            b'%' if matches!(next, b's' | b'(') && !self.follows_operand() => {
                self.cursor.bump(1);
                if next == b'(' {
                    self.cursor.pass(")")?;
                }
                self.cursor.bump(1);
            }
            b'?' if !self.follows_operand() => self.cursor.bump(1),
            byte if is_start(byte) => {
                self.cursor.take(is_part);
                return Ok(Form::Word);
            }
            byte if byte.is_ascii_punctuation() => {
                self.cursor.bump(1);
                match byte {
                    b'[' => self.brackets += 1,
                    b']' => self.brackets = self.brackets.saturating_sub(1),
                    _ => {}
                }
                return Ok(Form::Sign);
            }
            _ => return Err(Reason::UnknownForm),
        }
        Ok(Form::Value)
    }

    fn push(&mut self, form: Form, start: usize, line: u32) {
        self.tokens.push(Token {
            form,
            text: self.cursor.since(start),
            start,
            line,
            last_line: self.cursor.line(),
        });
    }

    /// A command ends the statement before it, which it runs.
    fn end_statement(&mut self, place: usize) {
        let line = self.cursor.line();
        self.tokens.push(Token {
            form: Form::Sign,
            text: ";",
            start: place,
            line,
            last_line: line,
        });
        self.statement = self.tokens.len();
        self.brackets = 0;
    }

    /// Moves behind the quote that ends a text. A doubled one does not end it, and neither does one
    /// behind `escape`.
    fn quoted(&mut self, quote: u8, escape: Option<u8>) -> Result<(), Reason> {
        self.cursor.bump(1);
        while !self.cursor.is_end() {
            let byte = self.cursor.peek();
            let is_pair =
                (byte == quote && self.cursor.peek_at(1) == quote) || escape == Some(byte);
            self.cursor.bump(if is_pair { 2 } else { 1 });
            if byte == quote && !is_pair {
                return Ok(());
            }
        }
        Err(Reason::UnknownForm)
    }

    /// `$1`, or a text between two equal `$tag$`.
    fn dollar(&mut self) -> Result<Form, Reason> {
        let start = self.cursor.place();
        self.cursor.bump(1);
        self.cursor.take(|byte| is_part(byte) && byte != b'$');
        if self.cursor.eat("$") {
            let tag = self.cursor.since(start);
            self.cursor.pass(tag)?;
        }
        Ok(Form::Value)
    }

    fn number(&mut self) {
        let start = self.cursor.place();
        self.cursor.take(|byte| byte.is_ascii_digit());
        // `1..2` is a range.
        if self.cursor.peek() == b'.' && self.cursor.peek_at(1) != b'.' {
            self.cursor.bump(1);
        }
        self.cursor.take(is_part);
        let is_power = self.cursor.since(start).ends_with(['e', 'E']);
        if is_power && matches!(self.cursor.peek(), b'+' | b'-') {
            self.cursor.bump(1);
            self.cursor.take(|byte| byte.is_ascii_digit());
        }
    }

    /// True when the last token is `sign`, directly before this place.
    fn follows(&self, sign: &str) -> bool {
        let last = self.tokens.last();
        last.is_some_and(|last| last.text == sign && last.start + 1 == self.cursor.place())
    }

    /// True after something that has a value, where `?` and `%` are operators.
    fn follows_operand(&self) -> bool {
        self.tokens.last().is_some_and(|last| match last.form {
            Form::Word => !super::clause::is_reserved(last.text),
            Form::Quoted | Form::Value => true,
            Form::Sign | Form::Command => matches!(last.text, ")" | "]"),
        })
    }

    /// True when the statement is `COPY ... FROM STDIN`.
    fn has_data(&self) -> bool {
        let statement = &self.tokens[self.statement..];
        let is_copy = statement.first().is_some_and(|token| token.is("copy"));
        is_copy
            && statement
                .windows(2)
                .any(|pair| pair[0].is("from") && pair[1].is("stdin"))
    }

    /// Moves over rows of data up to the line `\.`, or to the end.
    fn pass_data(&mut self) {
        self.cursor.take(|byte| byte != b'\n');
        while self.cursor.eat("\n") {
            let line = self.cursor.take(|byte| byte != b'\n');
            if line.trim_end() == "\\." {
                return;
            }
        }
    }

    /// Moves over spaces and comments.
    fn skip(&mut self) -> Result<(), Reason> {
        loop {
            self.cursor
                .take(|byte| byte.is_ascii_whitespace() || byte == 0x0b);
            if self.cursor.starts_with("--") {
                self.cursor.take(|byte| byte != b'\n');
            } else if self.cursor.eat("/*") {
                self.pass_comment()?;
            } else {
                return Ok(());
            }
        }
    }

    /// Moves behind the end of a comment that is open. It can hold others.
    fn pass_comment(&mut self) -> Result<(), Reason> {
        let mut depth = 1_u32;
        while depth > 0 {
            if self.cursor.is_end() {
                return Err(Reason::UnknownForm);
            }
            if self.cursor.eat("/*") {
                depth += 1;
            } else if self.cursor.eat("*/") {
                depth -= 1;
            } else {
                self.cursor.bump(1);
            }
        }
        Ok(())
    }
}

fn is_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte >= 0x80
}

fn is_part(byte: u8) -> bool {
    is_start(byte) || byte.is_ascii_digit() || byte == b'$'
}
