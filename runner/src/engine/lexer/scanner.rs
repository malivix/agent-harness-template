//! The `Scanner` type.

use super::super::Fuel;
use super::super::Limits;
use super::super::answer::Reason;
use super::super::facts::{
    Comment, Keyword, Operator, SourceLanguage, TextGap, TextName, TokenKind, Tokens,
};
use super::LineBreaks;

/// Moves over the bytes of a file and writes its tokens. All lexers use it.
///
/// A lexer looks at [`Scanner::peek`], moves, and then writes what it moved over, with the place
/// where that began. The scanner finds partners of brackets, line breaks and names, and it draws
/// fuel for each byte, so no lexer needs a stack or a count of its own for these.
///
/// It never goes back. A literal is written when it ends, and reading goes on from there, so the
/// time is linear.
#[derive(Debug)]
pub struct Scanner<'a> {
    language: SourceLanguage,
    text: &'a [u8],
    fuel: &'a mut Fuel,
    tokens: &'a mut Tokens,
    place: usize,
    /// The next line that no token has reached.
    next_line: usize,
    /// Brackets and templates without a partner yet.
    open: Vec<Open>,
    /// How many of each kind are in `open`. Without it a wrong bracket would search all of them.
    waiting: [u32; 4],
}

/// The kind of a template in `waiting`. Before it come the three brackets.
const TEMPLATE: usize = 3;

#[derive(Clone, Copy, Debug)]
struct Open {
    token: u32,
    kind: usize,
}

impl<'a> Scanner<'a> {
    /// Starts at the first byte, after a UTF-8 mark. It empties `tokens`.
    ///
    /// `words` are the words that the language reserves only in some places. They get the first
    /// numbers in `Tokens::names`, in this order.
    ///
    /// # Errors
    ///
    /// [`Reason::TooLarge`] above [`Limits::FILE_BYTES`], or [`Reason::OutOfFuel`].
    pub fn new(
        language: SourceLanguage,
        text: &'a [u8],
        words: &'static [&'static str],
        fuel: &'a mut Fuel,
        tokens: &'a mut Tokens,
    ) -> Result<Self, Reason> {
        tokens.clear();
        tokens.names.restart(words);
        if text.len() > Limits::FILE_BYTES {
            return Err(Reason::TooLarge);
        }
        fuel.draw(text.len() as u64)?;
        tokens.line_starts.push(0);
        let breaks = (1..).zip(text).filter(|(_, byte)| **byte == b'\n');
        tokens.line_starts.extend(breaks.map(|(next, _)| next));
        let mark = b"\xef\xbb\xbf";
        Ok(Self {
            language,
            text,
            fuel,
            tokens,
            place: if text.starts_with(mark) {
                mark.len()
            } else {
                0
            },
            next_line: 1,
            open: Vec::new(),
            waiting: [0; 4],
        })
    }

    /// The next byte, or `None` at the end.
    #[inline]
    #[must_use]
    pub fn peek(&self) -> Option<u8> {
        self.text.get(self.place).copied()
    }

    /// The byte `offset` places after the next one.
    #[inline]
    #[must_use]
    pub fn ahead(&self, offset: usize) -> Option<u8> {
        self.text.get(self.place + offset).copied()
    }

    /// The bytes that are left.
    #[must_use]
    pub fn rest(&self) -> &'a [u8] {
        self.text.get(self.place..).unwrap_or_default()
    }

    /// The place of the next byte. Give it to the call that writes the token.
    #[inline]
    #[must_use]
    pub fn place(&self) -> u32 {
        // A file has at most 8 MiB.
        u32::try_from(self.place).unwrap_or(u32::MAX)
    }

    /// The fuel, for bytes that a lexer looks at without moving.
    pub fn fuel(&mut self) -> &mut Fuel {
        self.fuel
    }

    /// The tokens so far, for a rule that depends on the token before.
    #[must_use]
    pub fn tokens(&self) -> &Tokens {
        self.tokens
    }

    /// Moves `count` bytes on, but not past the end.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    #[inline]
    pub fn bump(&mut self, count: usize) -> Result<(), Reason> {
        let next = (self.place + count).min(self.text.len());
        self.fuel.draw((next - self.place) as u64)?;
        self.place = next;
        Ok(())
    }

    /// Moves over all bytes for which `fits` is true. The result is how many.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    #[inline]
    pub fn take_while(&mut self, fits: impl Fn(u8) -> bool) -> Result<usize, Reason> {
        let rest = self.rest();
        let count = rest.iter().position(|&byte| !fits(byte));
        let count = count.unwrap_or(rest.len());
        self.bump(count)?;
        Ok(count)
    }

    /// Moves to the end of the line, before `\r\n` or `\n`.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    pub fn skip_line(&mut self) -> Result<(), Reason> {
        self.take_while(|byte| byte != b'\n')?;
        // A place after the break never belongs to a token, so this step back is no second visit.
        if self.peek() == Some(b'\n') && self.place > 0 && self.text[self.place - 1] == b'\r' {
            self.place -= 1;
        }
        Ok(())
    }

    /// Moves over a text up to and with `quote`. A backslash hides the byte after it. Call it
    /// after the first quote. False when the text has no end.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    pub fn quoted(&mut self, quote: u8, breaks: LineBreaks) -> Result<bool, Reason> {
        loop {
            self.take_while(|byte| byte != quote && byte != b'\\' && byte != b'\n')?;
            match self.peek() {
                None => return Ok(false),
                Some(b'\\') => {
                    let is_windows = self.ahead(1) == Some(b'\r') && self.ahead(2) == Some(b'\n');
                    self.bump(if is_windows { 3 } else { 2 })?;
                }
                Some(b'\n') if quote != b'\n' => match breaks {
                    LineBreaks::Stop => return Ok(false),
                    LineBreaks::Pass => self.bump(1)?,
                },
                Some(_) => {
                    self.bump(1)?;
                    return Ok(true);
                }
            }
        }
    }

    /// Writes a token from `start` to here.
    ///
    /// # Errors
    ///
    /// [`Reason::TooLarge`] above [`Limits::FILE_TOKENS`], or [`Reason::OutOfFuel`].
    pub fn emit(&mut self, kind: TokenKind, value: u32, start: u32) -> Result<(), Reason> {
        if self.tokens.kind.len() >= Limits::FILE_TOKENS {
            return Err(Reason::TooLarge);
        }
        self.push(kind, value, start)
    }

    /// Writes the word from `start` to here as a keyword or as a name.
    ///
    /// # Errors
    ///
    /// As [`Scanner::emit`].
    pub fn word(&mut self, start: u32) -> Result<(), Reason> {
        let word = self.text.get(start as usize..self.place);
        match Keyword::read(self.language, word.unwrap_or_default()) {
            Some(keyword) => self.emit(TokenKind::Keyword, keyword.code(), start),
            None => self.name(TokenKind::Name, start, start),
        }
    }

    /// Writes a name or a lifetime from `start` to here. Its text begins at `name_start`, which
    /// leaves out the mark of `r#type` and `'a`.
    ///
    /// # Errors
    ///
    /// As [`Scanner::emit`].
    pub fn name(&mut self, kind: TokenKind, start: u32, name_start: u32) -> Result<(), Reason> {
        let end = self.place();
        let value = self.tokens.names.add(self.text, name_start, end);
        self.emit(kind, value, start)
    }

    /// The bytes from `start` to here.
    #[must_use]
    pub fn read_since(&self, start: u32) -> &'a [u8] {
        let read = self.text.get(start as usize..self.place);
        read.unwrap_or_default()
    }

    /// Writes that the next token is a text which uses the name from `start` to `end`.
    pub fn text_name(&mut self, start: u32, end: u32) {
        let (token, name) = (
            self.next_token(),
            self.tokens.names.add(self.text, start, end),
        );
        self.tokens.text_names.push(TextName { token, name });
    }

    /// Moves over the longest operator here, writes it and finds the partner of a bracket. `None`
    /// when no operator of the language stands here; then nothing moved.
    ///
    /// # Errors
    ///
    /// As [`Scanner::emit`].
    pub fn operator(&mut self) -> Result<Option<Operator>, Reason> {
        let Some(operator) = Operator::read(self.language, self.rest()) else {
            return Ok(None);
        };
        let start = self.place();
        self.bump(operator.text().len())?;
        let token = self.next_token();
        self.emit(TokenKind::Operator, operator.code(), start)?;
        // The brackets are the first operators: `(`, `)`, `[`, `]`, `{`, `}`.
        let code = operator.code();
        let kind = (code / 2) as usize;
        if kind < TEMPLATE {
            if code % 2 == 0 {
                self.open(token, kind);
            } else {
                self.close(token, kind);
            }
        }
        Ok(Some(operator))
    }

    /// Writes the start of a text with code inside, from `start` to here.
    ///
    /// # Errors
    ///
    /// As [`Scanner::emit`].
    pub fn open_template(&mut self, start: u32) -> Result<(), Reason> {
        let token = self.next_token();
        self.emit(TokenKind::TemplateStart, 0, start)?;
        self.open(token, TEMPLATE);
        Ok(())
    }

    /// Writes the end of such a text, from `start` to here, and pairs the two.
    ///
    /// # Errors
    ///
    /// As [`Scanner::emit`].
    pub fn close_template(&mut self, start: u32) -> Result<(), Reason> {
        let token = self.next_token();
        self.emit(TokenKind::TemplateEnd, 0, start)?;
        self.close(token, TEMPLATE);
        Ok(())
    }

    /// Writes a comment from `start` to here.
    pub fn comment(&mut self, start: u32) {
        let end = self.place();
        self.tokens.comments.push(Comment { start, end });
    }

    /// Writes that the bytes from `start` to here are not understood.
    pub fn gap(&mut self, start: u32, reason: Reason) {
        let end = self.place();
        // Bad bytes in a row are one gap, so a binary file does not fill the memory.
        if let Some(last) = self.tokens.gaps.last_mut()
            && last.end == start
            && last.reason == reason
        {
            last.end = end;
            return;
        }
        self.tokens.gaps.push(TextGap { start, end, reason });
    }

    /// Moves over one byte that fits nothing. The last arm of each lexer calls it, so a lexer
    /// always moves on.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    pub fn unknown_byte(&mut self) -> Result<(), Reason> {
        let start = self.place();
        self.bump(1)?;
        self.gap(start, Reason::UnknownForm);
        Ok(())
    }

    /// Writes the last token. Every lexer ends with it.
    ///
    /// # Errors
    ///
    /// [`Reason::OutOfFuel`].
    pub fn finish(mut self) -> Result<(), Reason> {
        let end = self.place();
        self.push(TokenKind::End, 0, end)
    }

    fn next_token(&self) -> u32 {
        u32::try_from(self.tokens.kind.len()).unwrap_or(u32::MAX)
    }

    fn push(&mut self, kind: TokenKind, value: u32, start: u32) -> Result<(), Reason> {
        self.fuel.draw(1)?;
        let lines = &self.tokens.line_starts;
        let reached = self.next_line;
        while lines.get(self.next_line).is_some_and(|&line| line <= start) {
            self.next_line += 1;
        }
        let is_after_break = self.next_line > reached;
        let end = self.place();
        // Breaks inside of this token do not stand before the next one.
        while lines.get(self.next_line).is_some_and(|&line| line < end) {
            self.next_line += 1;
        }
        self.tokens.kind.push(kind);
        self.tokens.value.push(value);
        self.tokens.start.push(start);
        self.tokens.end.push(end);
        self.tokens.mate.push(Tokens::NONE);
        let flags = if is_after_break {
            Tokens::AFTER_BREAK
        } else {
            0
        };
        self.tokens.flags.push(flags);
        Ok(())
    }

    fn open(&mut self, token: u32, kind: usize) {
        self.open.push(Open { token, kind });
        self.waiting[kind] += 1;
    }

    /// Pairs `token` with the last open one of its kind. Those opened after it stay alone. Each
    /// is taken off once, so all calls together are linear.
    fn close(&mut self, token: u32, kind: usize) {
        if self.waiting[kind] == 0 {
            return;
        }
        while let Some(open) = self.open.pop() {
            self.waiting[open.kind] -= 1;
            if open.kind == kind {
                self.tokens.mate[open.token as usize] = token;
                self.tokens.mate[token as usize] = open.token;
                return;
            }
        }
    }
}
