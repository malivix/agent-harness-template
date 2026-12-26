//! Texts: plain, in quotes, and blocks of lines.

use super::{Reader, is_blank, is_break};
use crate::engine::answer::Reason;

/// What happens to the breaks at the end of a block of lines.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Chomp {
    /// One stays.
    Clip,
    /// None stays.
    Strip,
    /// All stay.
    Keep,
}

/// Where a text without quotes stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// In a block. Further lines of the text stand right of this column.
    Block(i64),
    /// In braces or brackets, whose signs end it.
    Flow,
}

impl Side {
    /// True when `column` is not inside of the block.
    fn is_left_of(self, column: i64) -> bool {
        matches!(self, Self::Block(indent) if column <= indent)
    }
}

impl Reader<'_> {
    /// Reads a text without quotes.
    pub(super) fn plain(&mut self, side: Side) -> Result<String, Reason> {
        if !self.starts_plain(side) {
            return Err(Reason::UnknownForm);
        }
        let mut text = String::new();
        let mut between = String::new();
        while self.cursor.peek() != b'#' {
            let start = self.cursor.place();
            while !self.ends_plain(side) {
                self.cursor.bump(1);
            }
            let part = self.cursor.since(start);
            if part.is_empty() {
                break;
            }
            text.push_str(&between);
            text.push_str(part);
            between.clear();
            between.push_str(self.cursor.take(|byte| byte == b' '));
            if is_break(self.cursor.peek()) {
                between = fold(self.breaks(b' '));
                if self.at_any_marker() {
                    break;
                }
            }
            let column = i64::try_from(self.cursor.column()).unwrap_or(i64::MAX);
            if between.is_empty() || side.is_left_of(column) {
                break;
            }
        }
        Ok(text)
    }

    fn starts_plain(&self, side: Side) -> bool {
        let is_joined = !is_blank(self.cursor.peek_at(1));
        match self.cursor.peek() {
            b'-' => is_joined,
            b'?' | b':' => is_joined && side != Side::Flow,
            b',' | b'[' | b']' | b'{' | b'}' | b'#' | b'&' | b'*' | b'!' | b'|' | b'>' | b'\''
            | b'"' | b'%' | b'@' | b'`' => false,
            byte => !is_blank(byte),
        }
    }

    fn ends_plain(&self, side: Side) -> bool {
        let is_sign = |sign: u8| side == Side::Flow && b",[]{}".contains(&sign);
        let next = self.cursor.peek_at(1);
        match self.cursor.peek() {
            b':' => is_blank(next) || is_sign(next),
            b'?' => side == Side::Flow,
            byte => is_blank(byte) || is_sign(byte),
        }
    }

    /// Reads a text in quotes.
    pub(super) fn quoted(&mut self) -> Result<String, Reason> {
        let quote = self.cursor.peek();
        self.cursor.bump(1);
        let mut text = String::new();
        loop {
            let is_plain = |byte: u8| !matches!(byte, b'\'' | b'"' | b'\\') && !is_blank(byte);
            text.push_str(self.cursor.take(is_plain));
            if self.cursor.is_end() {
                return Err(Reason::UnknownForm);
            }
            match self.cursor.peek() {
                b'\'' if quote == b'\'' && self.cursor.peek_at(1) == quote => {
                    text.push('\'');
                    self.cursor.bump(2);
                }
                byte if byte == quote => {
                    self.cursor.bump(1);
                    return Ok(text);
                }
                b'\\' if quote == b'"' => self.escape(&mut text)?,
                byte if is_blank(byte) => {
                    let spaces = self.cursor.take(|next| matches!(next, b' ' | b'\t'));
                    if is_break(self.cursor.peek()) {
                        text.push_str(&fold(self.quoted_breaks()?));
                    } else {
                        text.push_str(spaces);
                    }
                }
                other => {
                    text.push(char::from(other));
                    self.cursor.bump(1);
                }
            }
        }
    }

    fn escape(&mut self, text: &mut String) -> Result<(), Reason> {
        self.cursor.bump(1);
        let byte = self.cursor.peek();
        if is_break(byte) {
            // The break itself is gone, and empty lines after it stay.
            let breaks = self.quoted_breaks()?;
            text.extend((1..breaks).map(|_| '\n'));
            return Ok(());
        }
        self.cursor.bump(1);
        let sign = match byte {
            b'0' => '\0',
            b'a' => '\u{7}',
            b'b' => '\u{8}',
            b't' | b'\t' => '\t',
            b'n' => '\n',
            b'v' => '\u{b}',
            b'f' => '\u{c}',
            b'r' => '\r',
            b'e' => '\u{1b}',
            b' ' | b'"' | b'\\' | b'/' => char::from(byte),
            b'N' => '\u{85}',
            b'_' => '\u{a0}',
            b'L' => '\u{2028}',
            b'P' => '\u{2029}',
            b'x' => self.code(2)?,
            b'u' => self.code(4)?,
            b'U' => self.code(8)?,
            _ => return Err(Reason::UnknownForm),
        };
        text.push(sign);
        Ok(())
    }

    fn code(&mut self, digits: usize) -> Result<char, Reason> {
        let mut code = self.hex(digits)?;
        // JSON writes signs above 16 bits as two halves.
        if (0xd800..0xdc00).contains(&code) && self.cursor.eat("\\u") {
            let low = self.hex(4)?.checked_sub(0xdc00).filter(|low| *low < 0x400);
            let low = low.ok_or(Reason::UnknownForm)?;
            code = 0x1_0000 + ((code - 0xd800) << 10) + low;
        }
        char::from_u32(code).ok_or(Reason::UnknownForm)
    }

    fn hex(&mut self, digits: usize) -> Result<u32, Reason> {
        let mut code = 0_u32;
        for _ in 0..digits {
            let digit = char::from(self.cursor.peek()).to_digit(16);
            code = (code << 4) | digit.ok_or(Reason::UnknownForm)?;
            self.cursor.bump(1);
        }
        Ok(code)
    }

    /// Reads a block of lines after `|` or `>`.
    pub(super) fn block_scalar(&mut self, indent: i64) -> Result<String, Reason> {
        let is_folded = self.cursor.peek() == b'>';
        self.cursor.bump(1);
        let (chomp, step) = self.block_header()?;
        let least = usize::try_from(indent + 1).unwrap_or(0).max(1);
        let mut text = String::new();
        let (mut breaks, column) = match step {
            Some(step) => {
                let column = least + step - 1;
                (self.block_breaks(column), column)
            }
            None => self.first_breaks(least),
        };
        let mut last_break = "";
        while self.cursor.column() == column && !self.cursor.is_end() {
            text.extend((0..breaks).map(|_| '\n'));
            let is_text = !matches!(self.cursor.peek(), b' ' | b'\t');
            text.push_str(self.cursor.take(|byte| !is_break(byte)));
            last_break = if self.eat_break() { "\n" } else { "" };
            breaks = self.block_breaks(column);
            if self.cursor.column() != column || self.cursor.is_end() {
                break;
            }
            let is_joined = is_folded && is_text && !matches!(self.cursor.peek(), b' ' | b'\t');
            if !is_joined {
                text.push_str(last_break);
            } else if breaks == 0 {
                text.push(' ');
            }
        }
        if chomp != Chomp::Strip {
            text.push_str(last_break);
        }
        if chomp == Chomp::Keep {
            text.extend((0..breaks).map(|_| '\n'));
        }
        Ok(text)
    }

    /// The rest of the first line: how the end is cut, and the indentation when it is given.
    fn block_header(&mut self) -> Result<(Chomp, Option<usize>), Reason> {
        let (mut chomp, mut step) = (Chomp::Clip, None);
        for _ in 0..2 {
            match self.cursor.peek() {
                b'+' if chomp == Chomp::Clip => chomp = Chomp::Keep,
                b'-' if chomp == Chomp::Clip => chomp = Chomp::Strip,
                byte @ b'1'..=b'9' if step.is_none() => step = Some(usize::from(byte - b'0')),
                _ => break,
            }
            self.cursor.bump(1);
        }
        let is_joined = !is_blank(self.cursor.peek());
        self.take_spaces();
        if self.cursor.peek() == b'#' && !is_joined {
            self.cursor.take(|byte| !is_break(byte));
        }
        let is_over = self.eat_break() || self.cursor.is_end();
        is_over.then_some((chomp, step)).ok_or(Reason::UnknownForm)
    }

    /// The empty lines before the first one with text, and its indentation.
    fn first_breaks(&mut self, least: usize) -> (usize, usize) {
        let (mut breaks, mut widest) = (0, 0);
        loop {
            self.take_spaces();
            widest = widest.max(self.cursor.column());
            if !self.eat_break() {
                return (breaks, widest.max(least));
            }
            breaks += 1;
        }
    }

    /// Moves over empty lines and over the indentation of the next one.
    fn block_breaks(&mut self, indent: usize) -> usize {
        let mut breaks = 0;
        loop {
            while self.cursor.column() < indent && self.cursor.peek() == b' ' {
                self.cursor.bump(1);
            }
            if !self.eat_break() {
                return breaks;
            }
            breaks += 1;
        }
    }

    /// Moves over breaks with spaces or `other` between them, and counts them. It stops at a
    /// marker of a document.
    fn breaks(&mut self, other: u8) -> usize {
        let mut breaks = 0;
        while self.eat_break() {
            breaks += 1;
            if self.at_any_marker() {
                break;
            }
            self.cursor.take(|byte| byte == b' ' || byte == other);
        }
        breaks
    }

    fn quoted_breaks(&mut self) -> Result<usize, Reason> {
        let breaks = self.breaks(b'\t');
        if self.at_any_marker() {
            return Err(Reason::UnknownForm);
        }
        Ok(breaks)
    }

    fn eat_break(&mut self) -> bool {
        self.cursor.eat("\r\n") || self.cursor.eat("\n")
    }
}

/// One break between two lines is a space. Of more, the first one is gone.
fn fold(breaks: usize) -> String {
    match breaks {
        1 => " ".to_owned(),
        _ => "\n".repeat(breaks.saturating_sub(1)),
    }
}
