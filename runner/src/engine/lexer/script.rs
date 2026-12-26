//! The lexer for TypeScript and JavaScript.
//!
//! Two characters mean different things in different places: `/` divides or starts a regular
//! expression, and `<` compares or opens a tag. [`before::wants_operand`] decides it from the
//! tokens before. A wrong guess cannot stay silent: the tree reader then finds tokens that fit
//! nowhere and leaves a gap.

use super::super::Fuel;
use super::super::answer::Reason;
use super::super::facts::{Keyword, Operator, SourceLanguage, TokenKind, Tokens};
use super::{LineBreaks, Scanner};

/// The words that mean something only in some places. A name among them has its position here as its
/// number, and `Word` in `tree/script/word.rs` lists them in the same order.
pub(in crate::engine) const WORDS: &[&str] = &[
    "abstract",
    "accessor",
    "as",
    "asserts",
    "async",
    "constructor",
    "declare",
    "exports",
    "from",
    "get",
    "global",
    "implements",
    "infer",
    "interface",
    "is",
    "keyof",
    "module",
    "namespace",
    "of",
    "out",
    "override",
    "private",
    "protected",
    "public",
    "readonly",
    "require",
    "satisfies",
    "set",
    "static",
    "type",
    "unique",
    "using",
];

/// See [`tokens`](super::tokens). Only `TypeScript` has no
/// markup.
pub(super) fn tokens(
    language: SourceLanguage,
    text: &[u8],
    fuel: &mut Fuel,
    into: &mut Tokens,
) -> Result<(), Reason> {
    let mut lexer = Lexer {
        scanner: Scanner::new(language, text, WORDS, fuel, into)?,
        text,
        modes: Vec::new(),
        has_markup: language != SourceLanguage::TypeScript,
        no_pattern_until: 0,
        brackets: Vec::new(),
        brackets_end: 0,
    };
    if lexer.scanner.rest().starts_with(b"#!") {
        lexer.line_comment()?;
    }
    while let Some(byte) = lexer.scanner.peek() {
        match lexer.modes.last().copied() {
            None | Some(Mode::Hole { .. } | Mode::TypeArguments { .. }) => lexer.code(byte)?,
            Some(Mode::Template) => lexer.template_part()?,
            Some(Mode::Tag { .. }) => lexer.tag_part(byte)?,
            Some(Mode::Children { name }) => lexer.child(byte, name)?,
        }
    }
    lexer.scanner.finish()
}

/// Bytes of the file from the first number up to, but without, the second.
type Bytes = (u32, u32);

/// What the next byte belongs to. A list of these replaces recursion, so nested templates cost
/// no more than flat ones.
#[derive(Clone, Copy, Debug)]
enum Mode {
    /// Code between the brackets of a hole, with this many brackets open inside.
    Hole { braces: u32 },
    /// The text of a template.
    Template,
    /// The inside of an opening tag.
    Tag { name: Bytes, is_component: bool },
    /// What stands between two tags.
    Children { name: Bytes },
    /// The type arguments of a tag, with this many `<` open.
    TypeArguments { angles: u32 },
}

struct Lexer<'a> {
    scanner: Scanner<'a>,
    text: &'a [u8],
    modes: Vec<Mode>,
    has_markup: bool,
    /// No regular expression starts before this place.
    no_pattern_until: u32,
    /// Pairs of round brackets that a look found, in order, and where it ended.
    brackets: Vec<(u32, u32)>,
    brackets_end: u32,
}

impl Lexer<'_> {
    fn code(&mut self, byte: u8) -> Result<(), Reason> {
        let next = self.scanner.ahead(1);
        match byte {
            b' ' | b'\n' | b'\t' | 0x0b | 0x0c => self.scanner.take_while(is_space).map(drop),
            b'a'..=b'z' | b'A'..=b'Z' | b'_' | b'$' => self.word(self.scanner.place()),
            b'0'..=b'9' => self.number(),
            b'.' if next.is_some_and(|next| next.is_ascii_digit()) => self.number(),
            b'"' | b'\'' => self.string(byte),
            b'`' => self.template(),
            b'{' => self.brace_open(),
            b'}' => self.brace_close(),
            b'/' => self.slash(next),
            b'<' | b'>' => self.angle(byte),
            // `a?.5:b` has no optional chain.
            b'?' if next == Some(b'.')
                && self.scanner.ahead(2).is_some_and(|c| c.is_ascii_digit()) =>
            {
                self.single(Operator::Question)
            }
            b'#' | b'\\' if starts_word(&self.scanner.rest()[1..], byte) => {
                self.word(self.scanner.place())
            }
            // A lone one ends a line in the language, but not in the numbers of lines. So a rule
            // on line breaks could go wrong here, and that must show.
            b'\r' => {
                let start = self.scanner.place();
                self.scanner.take_while(|other| other == b'\r')?;
                if self.scanner.peek() != Some(b'\n') {
                    self.scanner.gap(start, Reason::UnknownForm);
                }
                Ok(())
            }
            0x80.. => self.wide(),
            _ => {
                if self.scanner.operator()?.is_none() {
                    self.scanner.unknown_byte()?;
                }
                Ok(())
            }
        }
    }

    /// Writes one byte as an operator, where the longest one would be wrong.
    fn single(&mut self, operator: Operator) -> Result<(), Reason> {
        let start = self.scanner.place();
        self.scanner.bump(1)?;
        let kind = TokenKind::Operator;
        self.scanner.emit(kind, operator.code(), start)
    }

    /// Moves over a name or a keyword. It can start with `#` and hold escapes such as `\u0061`.
    fn word(&mut self, start: u32) -> Result<(), Reason> {
        if self.scanner.peek() == Some(b'#') {
            self.scanner.bump(1)?;
        }
        loop {
            self.scanner.take_while(is_word)?;
            let rest = self.scanner.rest();
            match rest.first() {
                Some(b'\\') if rest.get(1) == Some(&b'u') => {
                    self.scanner.bump(2)?;
                    if self.scanner.peek() == Some(b'{') {
                        self.scanner.take_while(|byte| byte != b'}')?;
                        self.scanner.bump(1)?;
                    }
                }
                Some(0x80..) => match first_char(rest)? {
                    letter if is_name_part(letter) => self.scanner.bump(letter.len_utf8())?,
                    _ => break,
                },
                _ => break,
            }
        }
        self.scanner.word(start)
    }

    /// A character beyond ASCII outside of words and texts.
    fn wide(&mut self) -> Result<(), Reason> {
        let start = self.scanner.place();
        let letter = first_char(self.scanner.rest())?;
        if letter.is_alphabetic() {
            return self.word(start);
        }
        self.scanner.bump(letter.len_utf8())?;
        // The two separators end a line, as a lone `\r` does.
        if !is_wide_space(letter) {
            self.scanner.gap(start, Reason::UnknownForm);
        }
        Ok(())
    }

    fn number(&mut self) -> Result<(), Reason> {
        let start = self.scanner.place();
        let rest = self.scanner.rest();
        let has_base =
            rest[0] == b'0' && matches!(rest.get(1), Some(b'x' | b'X' | b'b' | b'B' | b'o' | b'O'));
        let mut has_dot = has_base;
        let mut before = b'0';
        let mut is_number = true;
        let length = rest.iter().position(|&byte| {
            let is_sign = matches!(byte, b'+' | b'-') && matches!(before, b'e' | b'E') && !has_base;
            let is_dot = byte == b'.' && !has_dot;
            // `1e5.x` and `1n.x` read a field.
            has_dot |= is_dot || matches!(byte, b'e' | b'E' | b'n');
            before = byte;
            is_number &=
                has_base || !byte.is_ascii_alphabetic() || matches!(byte, b'e' | b'E' | b'n');
            !(is_word(byte) || is_sign || is_dot)
        });
        self.scanner.bump(length.unwrap_or(rest.len()))?;
        // `0configFile`: the two belong to no one word.
        if !is_number {
            self.scanner.gap(start, Reason::UnknownForm);
        }
        self.scanner.emit(TokenKind::Number, 0, start)
    }

    fn string(&mut self, quote: u8) -> Result<(), Reason> {
        let start = self.scanner.place();
        self.scanner.bump(1)?;
        let is_closed = self.scanner.quoted(quote, LineBreaks::Stop)?;
        // A lone `\r` ends the line as well, unless a backslash stands before it.
        let inside = &self.text[start as usize..self.scanner.place() as usize];
        let is_broken = inside.contains(&b'\r')
            && (inside.windows(2)).any(|pair| pair[1] == b'\r' && pair[0] != b'\\');
        if is_closed && !is_broken {
            return self.scanner.emit(TokenKind::Text, 0, start);
        }
        self.scanner.gap(start, Reason::UnknownForm);
        Ok(())
    }

    fn slash(&mut self, next: Option<u8>) -> Result<(), Reason> {
        match next {
            Some(b'/') => return self.line_comment(),
            Some(b'*') => return self.block_comment(),
            _ => {}
        }
        if self.scanner.place() >= self.no_pattern_until
            && before::wants_operand(self.scanner.tokens())
            && let Some(length) = self.regex_length()?
        {
            let start = self.scanner.place();
            self.scanner.bump(length)?;
            return self.scanner.emit(TokenKind::Text, 0, start);
        }
        self.scanner.operator().map(drop)
    }

    /// The bytes of the regular expression here. `None` when the line ends before it does. Those
    /// bytes are read again, so the look draws fuel, and there is no second look on this line.
    fn regex_length(&mut self) -> Result<Option<usize>, Reason> {
        let rest = self.scanner.rest();
        let (mut is_escaped, mut is_in_class) = (true, false);
        let end = rest.iter().position(|&byte| {
            let was_escaped = std::mem::replace(&mut is_escaped, false);
            match byte {
                b'\n' => return true,
                _ if was_escaped => {}
                b'\\' => is_escaped = true,
                b'[' => is_in_class = true,
                b']' => is_in_class = false,
                b'/' => return !is_in_class,
                _ => {}
            }
            false
        });
        let end = end.unwrap_or(rest.len());
        if rest.get(end) != Some(&b'/') {
            self.no_pattern_until = self.scanner.place().saturating_add(row(end));
            self.draw_look(end)?;
            return Ok(None);
        }
        let flags = rest[end + 1..].iter().take_while(|&&byte| is_word(byte));
        Ok(Some(end + 1 + flags.count()))
    }

    fn line_comment(&mut self) -> Result<(), Reason> {
        let start = self.scanner.place();
        self.scanner
            .take_while(|byte| byte != b'\n' && byte != b'\r')?;
        self.scanner.comment(start);
        Ok(())
    }

    fn block_comment(&mut self) -> Result<(), Reason> {
        let start = self.scanner.place();
        self.scanner.bump(2)?;
        loop {
            self.scanner.take_while(|byte| byte != b'*')?;
            if self.scanner.peek().is_none() {
                self.scanner.gap(start, Reason::UnknownForm);
                return Ok(());
            }
            self.scanner.bump(1)?;
            if self.scanner.peek() == Some(b'/') {
                self.scanner.bump(1)?;
                self.scanner.comment(start);
                return Ok(());
            }
        }
    }

    fn brace_open(&mut self) -> Result<(), Reason> {
        if let Some(Mode::Hole { braces }) = self.modes.last_mut() {
            *braces += 1;
        }
        self.scanner.operator().map(drop)
    }

    fn brace_close(&mut self) -> Result<(), Reason> {
        match self.modes.last_mut() {
            Some(Mode::Hole { braces: 0 }) => drop(self.modes.pop()),
            Some(Mode::Hole { braces }) => *braces -= 1,
            _ => {}
        }
        self.scanner.operator().map(drop)
    }

    fn hole(&mut self) -> Result<(), Reason> {
        self.modes.push(Mode::Hole { braces: 0 });
        self.scanner.operator().map(drop)
    }

    /// Moves to the end of the template or behind the `$` of its next hole. True at a hole.
    fn find_hole(&mut self) -> Result<bool, Reason> {
        loop {
            self.scanner
                .take_while(|byte| !matches!(byte, b'`' | b'\\' | b'$'))?;
            match self.scanner.peek() {
                Some(b'\\') => self.scanner.bump(2)?,
                Some(b'$') => {
                    self.scanner.bump(1)?;
                    if self.scanner.peek() == Some(b'{') {
                        return Ok(true);
                    }
                }
                _ => return Ok(false),
            }
        }
    }

    /// The start of a template up to its first hole. Without a hole it is a plain text.
    fn template(&mut self) -> Result<(), Reason> {
        let start = self.scanner.place();
        self.scanner.bump(1)?;
        if self.find_hole()? {
            self.scanner.open_template(start)?;
            self.modes.push(Mode::Template);
            return self.hole();
        }
        if self.scanner.peek().is_none() {
            self.scanner.gap(start, Reason::UnknownForm);
            return Ok(());
        }
        self.scanner.bump(1)?;
        self.scanner.emit(TokenKind::Text, 0, start)
    }

    /// From a hole to the next one, or to the end.
    fn template_part(&mut self) -> Result<(), Reason> {
        let start = self.scanner.place();
        if self.find_hole()? {
            self.scanner.emit(TokenKind::Text, 0, start)?;
            return self.hole();
        }
        self.modes.pop();
        if self.scanner.peek().is_none() {
            self.scanner.gap(start, Reason::UnknownForm);
            return Ok(());
        }
        self.scanner.bump(1)?;
        self.scanner.close_template(start)
    }

    fn angle(&mut self, byte: u8) -> Result<(), Reason> {
        if let Some(Mode::TypeArguments { angles }) = self.modes.last_mut() {
            // `>>` closes two, so here each one is a token of its own.
            if byte == b'<' {
                *angles += 1;
                return self.single(Operator::Less);
            }
            *angles -= 1;
            if *angles == 0 {
                self.modes.pop();
            }
            return self.single(Operator::Greater);
        }
        if byte == b'<' && self.has_markup && self.is_tag()? {
            return self.open_tag();
        }
        self.scanner.operator().map(drop)
    }

    /// True when the `<` here opens a tag and not a comparison or a list of type parameters.
    fn is_tag(&mut self) -> Result<bool, Reason> {
        let tokens = self.scanner.tokens();
        if !before::wants_operand(tokens) || before::wants_type(tokens) {
            return Ok(false);
        }
        let rest = &self.scanner.rest()[1..];
        if rest.first() == Some(&b'>') {
            return Ok(true);
        }
        if !starts_word(rest, b'<') {
            return Ok(false);
        }
        let length = word_length(rest);
        let after = rest[length..].trim_ascii_start();
        self.draw_look(rest.len() - after.len())?;
        // `<T,>`, `<T = X>` and `<const T>` are parameters, and so is `<T extends X>`. But
        // `extends` can also be an attribute.
        if matches!(after.first(), Some(b',' | b'='))
            || (&rest[..length] == b"const" && starts_word(after, b'<'))
        {
            return Ok(false);
        }
        if let Some(bound) = after.strip_prefix(b"extends")
            && !bound.first().is_some_and(|&byte| is_word(byte))
        {
            let bound = bound.trim_ascii_start().first();
            return Ok(matches!(bound, Some(b'=' | b'>' | b'/')));
        }
        match after.strip_prefix(b">(") {
            Some(inside) => Ok(!self.is_signature(row(self.text.len() - inside.len() - 1))?),
            None => Ok(true),
        }
    }

    /// True for `<T>(x: T) => T` and for the member `<T>(x: T): T` of a type. `open` is the round
    /// bracket. The text between two tags cannot hold `=>`.
    fn is_signature(&mut self, open: u32) -> Result<bool, Reason> {
        if open >= self.brackets_end {
            self.look_for_brackets(open)?;
        }
        let pair = self.brackets.binary_search_by_key(&open, |pair| pair.0);
        let Some(&(_, close)) = pair.ok().and_then(|row| self.brackets.get(row)) else {
            return Ok(false);
        };
        let rest = &self.text[close as usize + 1..];
        let after = rest.trim_ascii_start();
        self.draw_look(rest.len() - after.len())?;
        let is_hole = matches!(self.modes.last(), Some(Mode::Hole { braces: 0 }));
        let is_member = !is_hole && before::is_member_start(self.scanner.tokens());
        Ok(after.starts_with(b"=>") || (is_member && after.starts_with(b":")))
    }

    /// Finds the partners of the round brackets from `open` on, up to its own or to the next
    /// closing tag. The next look starts behind them, so no byte is looked at twice.
    fn look_for_brackets(&mut self, open: u32) -> Result<(), Reason> {
        self.brackets.clear();
        let mut waiting = Vec::new();
        let mut place = open;
        for pair in self.text[open as usize..].windows(2) {
            match pair {
                b"</" => break,
                [b'(', _] => waiting.push(place),
                [b')', _] => self
                    .brackets
                    .extend(waiting.pop().map(|first| (first, place))),
                _ => {}
            }
            place += 1;
            if waiting.is_empty() {
                break;
            }
        }
        self.brackets.sort_unstable();
        self.brackets_end = place;
        self.draw_look((place - open) as usize)
    }

    /// Draws for bytes that were looked at without moving. The first eight are free.
    fn draw_look(&mut self, bytes: usize) -> Result<(), Reason> {
        self.scanner.fuel().draw(bytes.saturating_sub(8) as u64)
    }

    fn open_tag(&mut self) -> Result<(), Reason> {
        let bracket = self.scanner.place();
        self.scanner.bump(1)?;
        self.scanner.open_template(bracket)?;
        let start = self.scanner.place();
        let length = self.tag_word()?;
        let written = self.scanner.rest().get(..length).unwrap_or_default();
        let is_component = is_component(written);
        if is_component {
            self.component(written)?;
        } else if length > 0 {
            self.scanner.bump(length)?;
            self.scanner.emit(TokenKind::Markup, 0, start)?;
        }
        let name = (start, self.scanner.place());
        self.modes.push(Mode::Tag { name, is_component });
        Ok(())
    }

    /// The name of a component: `ui.Table` is two names with a dot.
    fn component(&mut self, name: &[u8]) -> Result<(), Reason> {
        for (index, part) in name.split(|&byte| byte == b'.').enumerate() {
            if index > 0 {
                self.single(Operator::Dot)?;
            }
            let start = self.scanner.place();
            self.scanner.bump(part.len())?;
            self.scanner.word(start)?;
        }
        Ok(())
    }

    /// The length of the name of a tag or of an attribute here.
    fn tag_word(&mut self) -> Result<usize, Reason> {
        let rest = self.scanner.rest();
        let fits = |&byte: &u8| is_word(byte) || byte >= 0x80 || matches!(byte, b'-' | b':' | b'.');
        let length = rest.iter().position(|byte| !fits(byte));
        let length = length.unwrap_or(rest.len());
        self.draw_look(length)?;
        match std::str::from_utf8(&rest[..length]) {
            Ok(_) => Ok(length),
            Err(_) => Err(Reason::NotText),
        }
    }

    fn tag_part(&mut self, byte: u8) -> Result<(), Reason> {
        let start = self.scanner.place();
        match byte {
            _ if is_space(byte) || byte == b'\r' => self.scanner.bump(1),
            b'/' => match self.scanner.ahead(1) {
                Some(b'/') => self.line_comment(),
                Some(b'*') => self.block_comment(),
                _ => self.close_empty_tag(),
            },
            b'>' => {
                if let Some(mode) = self.modes.last_mut()
                    && let Mode::Tag { name, .. } = *mode
                {
                    *mode = Mode::Children { name };
                }
                self.scanner.bump(1)?;
                self.scanner.emit(TokenKind::Markup, 0, start)
            }
            b'{' => self.hole(),
            b'=' => self.single(Operator::Equal),
            b'"' | b'\'' => {
                self.scanner.bump(1)?;
                self.scanner.take_while(|next| next != byte)?;
                if self.scanner.peek().is_none() {
                    self.scanner.gap(start, Reason::UnknownForm);
                    return Ok(());
                }
                self.scanner.bump(1)?;
                self.scanner.emit(TokenKind::Text, 0, start)
            }
            b'<' if before::is_after(self.scanner.tokens(), Operator::Equal) => self.open_tag(),
            b'<' => {
                self.modes.push(Mode::TypeArguments { angles: 1 });
                self.single(Operator::Less)
            }
            _ => self.attribute(),
        }
    }

    /// The name of an attribute. That of a component is the name of a property somewhere else.
    fn attribute(&mut self) -> Result<(), Reason> {
        let start = self.scanner.place();
        let length = self.tag_word()?;
        if length == 0 {
            return self.scanner.unknown_byte();
        }
        let is_plain = self.scanner.rest()[..length]
            .iter()
            .all(|&byte| is_word(byte));
        let is_property = matches!(
            self.modes.last(),
            Some(Mode::Tag {
                is_component: true,
                ..
            })
        );
        self.scanner.bump(length)?;
        if is_plain && is_property {
            return self.scanner.name(TokenKind::Name, start, start);
        }
        self.scanner.emit(TokenKind::Markup, 0, start)
    }

    fn close_empty_tag(&mut self) -> Result<(), Reason> {
        let start = self.scanner.place();
        self.scanner.bump(1)?;
        self.scanner
            .take_while(|byte| is_space(byte) || byte == b'\r')?;
        if self.scanner.peek() != Some(b'>') {
            self.scanner.gap(start, Reason::UnknownForm);
            return Ok(());
        }
        self.scanner.bump(1)?;
        self.modes.pop();
        self.scanner.close_template(start)
    }

    fn child(&mut self, byte: u8, name: Bytes) -> Result<(), Reason> {
        let start = self.scanner.place();
        match byte {
            b'<' if self.scanner.ahead(1) == Some(b'/') => self.close_tag(name),
            b'<' => self.open_tag(),
            b'{' => self.hole(),
            // The language forbids both here, so this is probably no text between tags.
            b'>' | b'}' => self.scanner.unknown_byte(),
            _ if is_space(byte) || byte == b'\r' => self
                .scanner
                .take_while(|next| is_space(next) || next == b'\r')
                .map(drop),
            _ => {
                self.scanner
                    .take_while(|next| !matches!(next, b'<' | b'{' | b'>' | b'}'))?;
                self.scanner.emit(TokenKind::Markup, 0, start)
            }
        }
    }

    /// The closing tag must have the name of the opening one. Else both stay without a partner.
    fn close_tag(&mut self, name: Bytes) -> Result<(), Reason> {
        let start = self.scanner.place();
        self.scanner.take_while(|byte| byte != b'>')?;
        let written = &self.text[start as usize + 2..self.scanner.place() as usize];
        let wanted = &self.text[name.0 as usize..name.1 as usize];
        let is_same = written.trim_ascii() == wanted && self.scanner.peek().is_some();
        self.scanner.bump(1)?;
        self.modes.pop();
        if is_same {
            return self.scanner.close_template(start);
        }
        self.scanner.gap(start, Reason::UnknownForm);
        Ok(())
    }
}

/// A place in the file. The limit of a file is far below `u32::MAX`.
fn row(place: usize) -> u32 {
    u32::try_from(place).unwrap_or(u32::MAX)
}

/// `<Table>` and `<ui.Table>` name code, `<table>` and `<my-table>` do not.
fn is_component(name: &[u8]) -> bool {
    let starts_large = name.first().is_some_and(|byte| !byte.is_ascii_lowercase());
    (starts_large || name.contains(&b'.')) && !name.iter().any(|byte| matches!(byte, b'-' | b':'))
}

fn is_space(byte: u8) -> bool {
    matches!(byte, b' ' | b'\n' | b'\t' | 0x0b | 0x0c)
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'$'
}

/// True when a name starts at `rest`. After a backslash that is the `u` of an escape.
fn starts_word(rest: &[u8], before: u8) -> bool {
    match rest.first() {
        Some(b'u') if before == b'\\' => true,
        _ if before == b'\\' => false,
        Some(b'\\') => rest.get(1) == Some(&b'u'),
        Some(&byte) => (is_word(byte) && !byte.is_ascii_digit()) || byte >= 0x80,
        None => false,
    }
}

fn word_length(rest: &[u8]) -> usize {
    rest.iter()
        .take_while(|&&byte| is_word(byte) || byte >= 0x80)
        .count()
}

/// The character at the start of `rest`, which is not empty.
fn first_char(rest: &[u8]) -> Result<char, Reason> {
    let window = &rest[..rest.len().min(4)];
    let sound = window.utf8_chunks().next().map(|chunk| chunk.valid());
    let first = sound.and_then(|text| text.chars().next());
    first.ok_or(Reason::NotText)
}

/// Close to `ID_Continue`. A character that is missing here leaves a gap and no wrong name.
fn is_name_part(letter: char) -> bool {
    letter.is_alphanumeric()
        || matches!(
            letter,
            '\u{200c}' | '\u{200d}' | '\u{b7}' | '\u{300}'..='\u{36f}'
        )
}

fn is_wide_space(letter: char) -> bool {
    let ends_line = matches!(letter, '\u{2028}' | '\u{2029}' | '\u{85}');
    letter == '\u{feff}' || (letter.is_whitespace() && !ends_line)
}

/// What the tokens so far say about the next one.
mod before {
    use super::{Keyword, Operator, TokenKind, Tokens, WORDS};

    fn operator(tokens: &Tokens, index: usize) -> Option<Operator> {
        let is_operator = tokens.kind[index] == TokenKind::Operator;
        is_operator.then(|| Operator::from_code(tokens.value[index]))?
    }

    fn keyword(tokens: &Tokens, index: usize) -> Option<Keyword> {
        let is_keyword = tokens.kind[index] == TokenKind::Keyword;
        // `a.default / 2`: behind a dot each word is a name.
        let is_member = index > 0
            && matches!(
                operator(tokens, index - 1),
                Some(Operator::Dot | Operator::OptionalDot)
            );
        (is_keyword && !is_member).then(|| Keyword::from_code(tokens.value[index]))?
    }

    /// True when the last token is this one.
    pub(super) fn is_after(tokens: &Tokens, wanted: Operator) -> bool {
        let last = tokens.len().checked_sub(1);
        last.is_some_and(|last| operator(tokens, last) == Some(wanted))
    }

    /// True when a value must follow. So `/` starts a regular expression and `<` a tag.
    pub(super) fn wants_operand(tokens: &Tokens) -> bool {
        let Some(last) = tokens.len().checked_sub(1) else {
            return true;
        };
        match tokens.kind[last] {
            TokenKind::Keyword => is_open_word(tokens, last),
            TokenKind::Operator => match operator(tokens, last) {
                Some(Operator::ParenClose) => is_after_head(tokens, last),
                Some(Operator::BraceClose) => is_after_block(tokens, last),
                Some(Operator::Not) => !is_after_sure_value(tokens, last),
                Some(Operator::BracketClose | Operator::Increment | Operator::Decrement) => false,
                _ => true,
            },
            TokenKind::Name => is_after_target(tokens, last),
            TokenKind::Number | TokenKind::Text | TokenKind::TemplateEnd | TokenKind::Markup => {
                false
            }
            TokenKind::TemplateStart
            | TokenKind::Lifetime
            | TokenKind::LineEnd
            | TokenKind::Indent
            | TokenKind::Dedent
            | TokenKind::End => true,
        }
    }

    /// False for a word that is a value itself, and for one that is a name here.
    fn is_open_word(tokens: &Tokens, index: usize) -> bool {
        keyword(tokens, index).is_some_and(|word| {
            !matches!(
                word,
                Keyword::This | Keyword::Super | Keyword::Null | Keyword::True | Keyword::False
            )
        })
    }

    /// The `)` at `index` ends the head of `if`, `while`, `for` or `with`.
    fn is_after_head(tokens: &Tokens, index: usize) -> bool {
        let open = tokens.mate[index];
        if open == Tokens::NONE || open == 0 {
            return false;
        }
        let first = open as usize - 1;
        let word = keyword(tokens, first);
        let is_await = word == Some(Keyword::Await) && first > 0;
        let word = if is_await {
            keyword(tokens, first - 1)
        } else {
            word
        };
        matches!(
            word,
            Some(Keyword::If | Keyword::While | Keyword::For | Keyword::With)
        )
    }

    /// The `}` at `index` ends a block or a body and no object.
    fn is_after_block(tokens: &Tokens, index: usize) -> bool {
        let open = tokens.mate[index];
        if open == Tokens::NONE || open == 0 {
            return true;
        }
        let first = open as usize - 1;
        if tokens.kind[first] == TokenKind::Keyword {
            return matches!(
                keyword(tokens, first),
                Some(
                    Keyword::Else | Keyword::Do | Keyword::Try | Keyword::Finally | Keyword::Catch
                )
            );
        }
        operator(tokens, first).is_none_or(|before| {
            (before == Operator::Colon && is_statement_colon(tokens, first))
                || matches!(
                    before,
                    Operator::Semicolon
                        | Operator::BraceOpen
                        | Operator::BraceClose
                        | Operator::ParenClose
                        | Operator::FatArrow
                        | Operator::Greater
                )
        })
    }

    /// The most tokens that a look back passes, so many of them cost no more than the file.
    const MOST_BACK: usize = 32;

    /// The token before the one at `index`, or before its partner when it closes a bracket.
    fn step_back(tokens: &Tokens, index: usize) -> Option<usize> {
        let mate = tokens.mate[index];
        let first = if mate == Tokens::NONE {
            index
        } else {
            index.min(mate as usize)
        };
        first.checked_sub(1)
    }

    /// The `:` at `index` ends `case a:`, `default:` or a label. A block follows, and no object.
    fn is_statement_colon(tokens: &Tokens, index: usize) -> bool {
        let Some(last) = index.checked_sub(1) else {
            return false;
        };
        let starts_statement = |name: usize| {
            name == 0
                || matches!(
                    operator(tokens, name - 1),
                    Some(
                        Operator::Semicolon
                            | Operator::BraceClose
                            | Operator::ParenClose
                            | Operator::Colon
                    )
                )
                || tokens.flags[name] & Tokens::AFTER_BREAK != 0
        };
        if keyword(tokens, last) == Some(Keyword::Default)
            || (tokens.kind[last] == TokenKind::Name && starts_statement(last))
        {
            return true;
        }
        // Each `:` on the way back needs a `?` of its own, or it is the one before a value.
        let mut colons = 0_u32;
        let mut place = Some(last);
        for _ in 0..MOST_BACK {
            let Some(own) = place else {
                return false;
            };
            match (keyword(tokens, own), operator(tokens, own)) {
                (Some(Keyword::Case), _) => return colons == 0,
                (_, Some(Operator::Colon)) => colons += 1,
                (_, Some(Operator::Question)) if colons > 0 => colons -= 1,
                (_, Some(Operator::Question | Operator::Semicolon | Operator::BraceOpen)) => {
                    return false;
                }
                _ => {}
            }
            place = step_back(tokens, own);
        }
        false
    }

    /// The name at `index` is the `of` of `for (const a of b)`, so a value follows.
    fn is_after_target(tokens: &Tokens, index: usize) -> bool {
        if WORDS.get(tokens.value[index] as usize) != Some(&"of") {
            return false;
        }
        let mut place = index.checked_sub(1);
        let ends_target = |own: usize| {
            tokens.kind[own] == TokenKind::Name
                || matches!(
                    operator(tokens, own),
                    Some(Operator::BraceClose | Operator::BracketClose | Operator::ParenClose)
                )
        };
        if !place.is_some_and(ends_target) {
            return false;
        }
        for _ in 0..MOST_BACK {
            let Some(own) = place else {
                return false;
            };
            match operator(tokens, own) {
                Some(Operator::ParenOpen) if own > 0 => {
                    let before = keyword(tokens, own - 1);
                    let is_await = before == Some(Keyword::Await) && own > 1;
                    let before = if is_await {
                        keyword(tokens, own - 2)
                    } else {
                        before
                    };
                    return before == Some(Keyword::For);
                }
                Some(Operator::Semicolon | Operator::BraceOpen | Operator::Equal) => return false,
                _ => place = step_back(tokens, own),
            }
        }
        false
    }

    /// The `!` at `index` stands behind a value, as in `x! / y`.
    fn is_after_sure_value(tokens: &Tokens, index: usize) -> bool {
        let mut first = index;
        while first > 0 && operator(tokens, first) == Some(Operator::Not) {
            // `a !b` is no such mark, and neither is one on a new line.
            if tokens.start[first] != tokens.end[first - 1] {
                return false;
            }
            first -= 1;
        }
        let kind = tokens.kind[first];
        matches!(
            kind,
            TokenKind::Name | TokenKind::TemplateEnd | TokenKind::Text
        ) || (kind == TokenKind::Keyword && !is_open_word(tokens, first))
            || matches!(
                operator(tokens, first),
                Some(Operator::ParenClose | Operator::BracketClose)
            )
    }

    /// A tag cannot stand behind this word, but type parameters can: `new <T>() => T`, and a
    /// method with the name `delete<T>()`.
    pub(super) fn wants_type(tokens: &Tokens) -> bool {
        let word = tokens.len().checked_sub(1);
        let word = word.and_then(|last| keyword(tokens, last));
        word.is_some_and(|word| {
            !matches!(
                word,
                Keyword::Return
                    | Keyword::Case
                    | Keyword::Default
                    | Keyword::Else
                    | Keyword::Do
                    | Keyword::Yield
                    | Keyword::Await
                    | Keyword::Throw
                    | Keyword::Typeof
                    | Keyword::Void
            )
        })
    }

    /// A member of a type can start here, or one with the name `void` or `typeof` did.
    pub(super) fn is_member_start(tokens: &Tokens) -> bool {
        let Some(last) = tokens.len().checked_sub(1) else {
            return false;
        };
        let is_name = matches!(keyword(tokens, last), Some(Keyword::Typeof | Keyword::Void));
        let before = last.checked_sub(usize::from(is_name));
        before.is_some_and(|before| {
            matches!(
                operator(tokens, before),
                Some(Operator::BraceOpen | Operator::Semicolon | Operator::Comma)
            )
        })
    }
}
