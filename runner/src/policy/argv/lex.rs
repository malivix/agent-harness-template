//! The shell lexer of [`super`]: it splits a line into simple commands of tokens and collects
//! the scripts nested in it. It never runs or expands anything.
//!
//! It reads quotes (`'...'`, `"..."`, ANSI-C `$'...'`, `$"..."`) and backslashes, and finds
//! the end of `$(...)`, backticks, `${...}`, `$((...))` and `((...))` with quotes, nested
//! scripts and here-documents taken into account. Redirections become tokens of their own: an
//! output target is a [`Kind::Write`], an input file a [`Kind::Read`], a here-document or
//! here-string a [`Kind::Stdin`] holding its text. A here-document delimiter follows bash: the
//! word with its quotes removed, spaces inside quotes included; a body whose delimiter has no
//! quotes is searched for command substitutions. Each token records how much of it the shell
//! decides when it runs ([`Dyn`]).

/// The longest line, in characters, the lexer reads; a longer one is refused as
/// [`Lexed::oversized`].
pub const MAX_LINE: usize = 256 * 1024;

/// How deep quotes and substitutions may nest in a line before the lexer stops reading it and
/// marks it [`Lexed::oversized`]: each helper that reads a nested form adds one level, so the
/// lexer's own stack stays small whatever the line holds.
pub const MAX_NESTING: usize = 64;

/// A form nested past [`MAX_NESTING`].
#[derive(Debug)]
struct TooDeep;

/// What a helper read, or [`TooDeep`].
type Scan<T> = Result<T, TooDeep>;

/// `Err(TooDeep)` when `depth` is past [`MAX_NESTING`].
fn within(depth: usize) -> Scan<()> {
    if depth > MAX_NESTING {
        Err(TooDeep)
    } else {
        Ok(())
    }
}

/// How much of a word the shell decides when it runs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Dyn {
    /// Every character is literal.
    #[default]
    Static,
    /// Part of it comes from an expansion or a glob, but it stays one word.
    Quoted,
    /// An unquoted expansion or brace list: it may become any words, flags included, or none.
    Bare,
}

/// What a token is to its command.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// An argument or the program.
    #[default]
    Word,
    /// A redirection operator, or the descriptor a `>&` or `<&` names.
    Redirect,
    /// The file an output redirection writes.
    Write,
    /// The file an input redirection reads.
    Read,
    /// The text of a here-document or here-string the command reads on stdin.
    Stdin,
}

/// One token of a simple command.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tok {
    /// The text, quotes removed. A substitution keeps its script text.
    pub text: String,
    /// How much of it the shell decides.
    pub dynamic: Dyn,
    /// What it is.
    pub kind: Kind,
}

impl Tok {
    /// A literal word.
    #[must_use]
    pub fn word(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            ..Self::default()
        }
    }
}

/// What [`lex`] found: the simple commands, and the scripts of substitutions.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Lexed {
    /// The simple commands, each a non-empty token list.
    pub commands: Vec<Vec<Tok>>,
    /// The scripts of `$(...)`, backticks, `<(...)` and `>(...)`, wherever they sit.
    pub nested: Vec<String>,
    /// A quote, backtick or parenthesis is left open, so the shell would read the line
    /// otherwise.
    pub unbalanced: bool,
    /// The line is longer than [`MAX_LINE`] or nests deeper than [`MAX_NESTING`], so the
    /// lexer stopped reading it.
    pub oversized: bool,
}

/// A here-document waiting for its body.
struct Heredoc {
    delimiter: String,
    strip_tabs: bool,
    expands: bool,
    /// The command and token index of its [`Kind::Stdin`] token.
    slot: (usize, usize),
}

/// Splits `line` into simple commands and collects the scripts nested in it.
#[must_use]
pub fn lex(line: &str) -> Lexed {
    if line.chars().count() > MAX_LINE {
        return Lexed {
            oversized: true,
            ..Lexed::default()
        };
    }
    let chars: Vec<char> = line.chars().collect();
    let mut lexer = Lexer {
        chars: &chars,
        at: 0,
        out: Lexed::default(),
        words: Vec::new(),
        word: Tok::default(),
        started: false,
        brace: false,
        target: Kind::Word,
        heredocs: Vec::new(),
    };
    lexer.run();
    lexer.out
}

/// The scripts of the substitutions in `text`, read as the body of a double-quoted word or of
/// an unquoted here-document: `$(...)`, backticks, and those inside `${...}` and `$((...))`.
/// `depth` is how deep `text` sits in the line.
fn substitutions(text: &str, depth: usize) -> Scan<Vec<String>> {
    within(depth)?;
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(&c) = chars.get(at) {
        at += 1;
        match c {
            '\\' => at += 1,
            '`' => {
                let (script, next) = backtick_body(&chars, at);
                out.push(script);
                at = next;
            }
            '$' => {
                let (found, next) = dollar_scripts(&chars, at, depth)?;
                out.extend(found);
                at = next;
            }
            _ => {}
        }
    }
    Ok(out)
}

/// The scripts of the `$` form at `chars[at..]` (just after the `$`), and the index after it.
fn dollar_scripts(chars: &[char], at: usize, depth: usize) -> Scan<(Vec<String>, usize)> {
    Ok(match (chars.get(at), chars.get(at + 1)) {
        (Some('('), Some('(')) => {
            let (body, next) = enclosed(chars, at + 1, depth + 1)?;
            let next = next.min(chars.len());
            (substitutions(&body, depth + 1)?, next)
        }
        (Some('('), _) => {
            let (body, next) = enclosed(chars, at + 1, depth + 1)?;
            let next = next.min(chars.len());
            (vec![body], next)
        }
        (Some('{'), _) => {
            let (body, next) = braced(chars, at + 1, depth + 1)?;
            (substitutions(&body, depth + 1)?, next)
        }
        _ => (Vec::new(), at),
    })
}

/// `at + 1` when `chars[at]` is `want`, else `at`.
fn skip_char(chars: &[char], at: usize, want: char) -> usize {
    if chars.get(at) == Some(&want) {
        at + 1
    } else {
        at
    }
}

/// The text from `start` up to the `)` that closes a `(` just before it, and the index after
/// that `)`; the rest of the line when none closes it.
fn enclosed(chars: &[char], start: usize, depth: usize) -> Scan<(String, usize)> {
    Ok(match close_paren(chars, start, depth)? {
        Some(end) => (chars[start..end].iter().collect(), end + 1),
        None => (chars[start.min(chars.len())..].iter().collect(), usize::MAX),
    })
}

/// The text from `start` up to the `}` that closes a `${`, and the index after it.
fn braced(chars: &[char], start: usize, depth: usize) -> Scan<(String, usize)> {
    within(depth)?;
    let mut open = 1;
    let mut at = start;
    while let Some(&c) = chars.get(at) {
        match c {
            '\\' => at += 1,
            '{' => open += 1,
            '}' => {
                open -= 1;
                if open == 0 {
                    return Ok((chars[start..at].iter().collect(), at + 1));
                }
            }
            '\'' => at = find_from(chars, at + 1, '\''),
            '"' => at = after_double(chars, at + 1, depth + 1)?.saturating_sub(1),
            '$' if chars.get(at + 1) == Some(&'(') => {
                at = close_paren(chars, at + 2, depth + 1)?.unwrap_or(chars.len());
            }
            _ => {}
        }
        at += 1;
    }
    Ok((
        chars[start.min(chars.len())..].iter().collect(),
        chars.len(),
    ))
}

/// The index of the next `stop` at or after `at`, or the end.
fn find_from(chars: &[char], at: usize, stop: char) -> usize {
    chars
        .get(at..)
        .and_then(|rest| rest.iter().position(|next| *next == stop))
        .map_or(chars.len(), |offset| at + offset)
}

/// The index after the `"` that closes a double-quoted word whose text starts at `start`.
fn after_double(chars: &[char], start: usize, depth: usize) -> Scan<usize> {
    within(depth)?;
    let mut at = start;
    while let Some(&c) = chars.get(at) {
        at += 1;
        match c {
            '"' => return Ok(at),
            '\\' => at += 1,
            '`' => at = backtick_body(chars, at).1,
            '$' if chars.get(at) == Some(&'(') => {
                at = close_paren(chars, at + 1, depth + 1)?.map_or(chars.len(), |end| end + 1);
            }
            _ => {}
        }
    }
    Ok(chars.len())
}

/// The script of a backtick substitution whose text starts at `start`, with `` \` ``, `\\` and
/// `\$` unescaped, and the index after the closing backtick.
fn backtick_body(chars: &[char], start: usize) -> (String, usize) {
    let mut at = start;
    let mut text = String::new();
    while let Some(&c) = chars.get(at) {
        at += 1;
        match c {
            '`' => return (text, at),
            '\\' if matches!(chars.get(at), Some('`' | '\\' | '$')) => {
                text.extend(chars.get(at));
                at += 1;
            }
            other => text.push(other),
        }
    }
    (text, at)
}

/// True when `chars[at]` starts a word: the line start, or after a blank or an operator.
fn word_start(chars: &[char], at: usize) -> bool {
    at == 0
        || chars
            .get(at - 1)
            .is_some_and(|c| c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')'))
}

/// The index of the `)` that closes a `(` just before `start`, reading quotes, nested
/// substitutions, comments and here-documents; `None` when nothing closes it.
fn close_paren(chars: &[char], start: usize, depth: usize) -> Scan<Option<usize>> {
    within(depth)?;
    let mut open = 1usize;
    let mut at = start;
    let mut pending: Vec<(String, bool)> = Vec::new();
    while let Some(&c) = chars.get(at) {
        let next = match c {
            '\\' => at + 2,
            '\'' => find_from(chars, at + 1, '\'') + 1,
            '"' => after_double(chars, at + 1, depth + 1)?,
            '`' => backtick_body(chars, at + 1).1,
            '#' if word_start(chars, at) => find_from(chars, at, '\n'),
            '<' if chars.get(at + 1) == Some(&'<') && chars.get(at + 2) == Some(&'<') => at + 3,
            '<' if chars.get(at + 1) == Some(&'<') => {
                let read = delimiter(chars, at + 2);
                pending.push((read.word, read.strip_tabs));
                read.next
            }
            '\n' => {
                let mut after = at + 1;
                for (delimiter, strip) in pending.drain(..) {
                    after = body_end(chars, after, (&delimiter, strip)).1;
                }
                after
            }
            '(' => {
                open += 1;
                at + 1
            }
            ')' => {
                open -= 1;
                if open == 0 {
                    return Ok(Some(at));
                }
                at + 1
            }
            _ => at + 1,
        };
        at = next;
    }
    Ok(None)
}

/// A here-document delimiter as read.
struct Delimiter {
    word: String,
    strip_tabs: bool,
    expands: bool,
    next: usize,
}

/// Reads the delimiter of a here-document after `<<` at `chars[start..]`: an optional `-`,
/// blanks, then one word whose quotes are removed (spaces inside quotes stay). A word with any
/// quote or backslash marks a body that is not expanded.
fn delimiter(chars: &[char], start: usize) -> Delimiter {
    let mut at = start;
    let strip_tabs = chars.get(at) == Some(&'-');
    if strip_tabs {
        at += 1;
    }
    while chars.get(at).is_some_and(|c| *c == ' ' || *c == '\t') {
        at += 1;
    }
    let mut delimiter = String::new();
    let mut expands = true;
    while let Some(&c) = chars.get(at) {
        at += 1;
        match c {
            '\'' | '"' => {
                expands = false;
                let end = find_from(chars, at, c);
                delimiter.extend(chars.get(at..end).unwrap_or_default());
                at = (end + 1).min(chars.len());
            }
            '\\' => {
                expands = false;
                delimiter.extend(chars.get(at));
                at += 1;
            }
            c if c.is_whitespace() || matches!(c, ';' | '&' | '|' | '(' | ')' | '<' | '>') => {
                at -= 1;
                break;
            }
            other => delimiter.push(other),
        }
    }
    Delimiter {
        word: delimiter,
        strip_tabs,
        expands,
        next: at,
    }
}

/// The body of a here-document whose lines start at `chars[start..]`, and the index after its
/// delimiter line (the end when there is none).
fn body_end(chars: &[char], start: usize, close: (&str, bool)) -> (String, usize) {
    let (delimiter, strip_tabs) = close;
    let mut at = start;
    let mut body = String::new();
    while at < chars.len() {
        let end = find_from(chars, at, '\n');
        let line: String = chars[at..end].iter().collect();
        at = (end + 1).min(chars.len());
        let line = if strip_tabs {
            line.trim_start_matches('\t').to_owned()
        } else {
            line
        };
        if line.trim_end() == delimiter {
            break;
        }
        body.push_str(&line);
        body.push('\n');
    }
    (body, at)
}

/// Decodes the ANSI-C quoted text of `$'...'` that starts at `start`; returns the text and
/// the index after the closing quote.
fn ansi_c(chars: &[char], start: usize) -> (String, usize) {
    let mut at = start;
    let mut text = String::new();
    while let Some(&c) = chars.get(at) {
        at += 1;
        match c {
            '\'' => return (text, at),
            '\\' => {
                let (decoded, next) = ansi_escape(chars, at);
                text.push_str(&decoded);
                at = next;
            }
            other => text.push(other),
        }
    }
    (text, at)
}

/// One escape of an ANSI-C string after its backslash: the text and the index after it.
fn ansi_escape(chars: &[char], at: usize) -> (String, usize) {
    let Some(&c) = chars.get(at) else {
        return ("\\".to_owned(), at);
    };
    let simple = match c {
        'n' => Some('\n'),
        't' => Some('\t'),
        'r' => Some('\r'),
        'a' => Some('\u{7}'),
        'b' => Some('\u{8}'),
        'e' | 'E' => Some('\u{1b}'),
        'f' => Some('\u{c}'),
        'v' => Some('\u{b}'),
        '\\' | '\'' | '"' | '?' => Some(c),
        _ => None,
    };
    if let Some(found) = simple {
        return (found.to_string(), at + 1);
    }
    let (radix, skip, most) = match c {
        'x' => (16, 1, 2),
        'u' => (16, 1, 4),
        'U' => (16, 1, 8),
        '0'..='7' => (8, 0, 3),
        _ => return (format!("\\{c}"), at + 1),
    };
    let digits: String = chars[at + skip..]
        .iter()
        .take(most)
        .take_while(|digit| digit.is_digit(radix))
        .collect();
    let value = u32::from_str_radix(&digits, radix)
        .ok()
        .and_then(char::from_u32);
    match value {
        Some(found) if !digits.is_empty() => (found.to_string(), at + skip + digits.len()),
        _ => (format!("\\{c}"), at + 1),
    }
}

/// The word being built and the command it joins.
struct Lexer<'a> {
    chars: &'a [char],
    at: usize,
    out: Lexed,
    words: Vec<Tok>,
    word: Tok,
    started: bool,
    /// The word holds an unquoted `{`.
    brace: bool,
    /// The kind the next word takes: a redirection target.
    target: Kind,
    heredocs: Vec<Heredoc>,
}

impl Lexer<'_> {
    /// What a helper read; a form nested too deep marks the line oversized and ends it.
    fn scan<T>(&mut self, found: Scan<T>) -> Option<T> {
        if found.is_err() {
            self.out.oversized = true;
            self.mark(Dyn::Bare);
            self.at = self.chars.len();
        }
        found.ok()
    }

    /// The text of a parenthesized form opened at the current index, and the index after it;
    /// an open one runs to the end and leaves the line unbalanced.
    fn enclosed(&mut self) -> Option<(String, usize)> {
        let (body, next) = self.scan(enclosed(self.chars, self.at + 1, 1))?;
        if next == usize::MAX {
            self.out.unbalanced = true;
            self.mark(Dyn::Bare);
        }
        Some((body, next.min(self.chars.len())))
    }

    fn peek(&self) -> Option<char> {
        self.chars.get(self.at).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<char> {
        self.chars.get(self.at + offset).copied()
    }

    fn push(&mut self, c: char) {
        self.started = true;
        self.word.text.push(c);
    }

    fn mark(&mut self, level: Dyn) {
        self.started = true;
        self.word.dynamic = self.word.dynamic.max(level);
    }

    fn end_word(&mut self) {
        if !self.started {
            return;
        }
        let mut tok = std::mem::take(&mut self.word);
        if self.brace && (tok.text.contains(',') || tok.text.contains("..")) {
            tok.dynamic = Dyn::Bare;
        }
        tok.kind = std::mem::take(&mut self.target);
        self.words.push(tok);
        self.started = false;
        self.brace = false;
    }

    fn end_command(&mut self) {
        self.end_word();
        self.target = Kind::Word;
        let words = std::mem::take(&mut self.words);
        if !words.is_empty() {
            self.out.commands.push(words);
        }
    }

    fn run(&mut self) {
        while let Some(c) = self.peek() {
            self.at += 1;
            self.step(c);
        }
        if self.target != Kind::Word {
            self.mark(Dyn::Bare);
        }
        self.end_command();
        self.fill_heredocs();
    }

    fn step(&mut self, c: char) {
        match c {
            '\'' => self.single(),
            '"' => self.double(),
            '$' => self.dollar(Dyn::Bare),
            '`' => self.backtick(Dyn::Bare),
            '\\' => self.escape(),
            '<' | '>' if self.peek() == Some('(') => self.process(),
            '<' | '>' => self.redirect(c),
            '&' if self.peek() == Some('>') => self.redirect(c),
            '(' if self.peek() == Some('(') && self.words.is_empty() && !self.started => {
                self.arithmetic();
            }
            '#' if !self.started => self.at = find_from(self.chars, self.at, '\n'),
            '\n' => {
                self.end_command();
                self.fill_heredocs();
            }
            ';' | '&' | '|' | '(' | ')' => self.end_command(),
            blank if blank.is_whitespace() => self.end_word(),
            '*' | '?' | '[' => {
                self.mark(Dyn::Quoted);
                self.push(c);
            }
            '{' => {
                self.brace = true;
                self.push(c);
            }
            other => self.push(other),
        }
    }

    fn single(&mut self) {
        let end = find_from(self.chars, self.at, '\'');
        self.started = true;
        self.word
            .text
            .extend(self.chars.get(self.at..end).unwrap_or_default());
        if end >= self.chars.len() {
            self.mark(Dyn::Bare);
            self.out.unbalanced = true;
        }
        self.at = (end + 1).min(self.chars.len());
    }

    /// Reads a double-quoted word; `$"..."` reads the same way.
    fn double(&mut self) {
        self.started = true;
        while let Some(c) = self.peek() {
            self.at += 1;
            match c {
                '"' => return,
                '\\' => match self.peek() {
                    Some('\n') => self.at += 1,
                    Some(escaped @ ('$' | '`' | '"' | '\\')) => {
                        self.at += 1;
                        self.push(escaped);
                    }
                    _ => self.push('\\'),
                },
                '$' => self.dollar(Dyn::Quoted),
                '`' => self.backtick(Dyn::Quoted),
                other => self.push(other),
            }
        }
        self.mark(Dyn::Bare);
        self.out.unbalanced = true;
    }

    /// Reads the form after a `$`; `level` is what an expansion makes of the word.
    fn dollar(&mut self, level: Dyn) {
        match (self.peek(), self.peek_at(1)) {
            (Some('('), Some('(')) => {
                let Some((body, next)) = self.enclosed() else {
                    return;
                };
                let Some(found) = self.scan(substitutions(&body, 1)) else {
                    return;
                };
                self.out.nested.extend(found);
                self.at = next;
                self.mark(level);
                self.word.text.push_str("$(");
                self.word.text.push_str(&body);
                self.word.text.push(')');
            }
            (Some('('), _) => {
                let Some((body, next)) = self.enclosed() else {
                    return;
                };
                self.at = next;
                self.substituted(body, level);
            }
            (Some('{'), _) => {
                let Some((body, next)) = self.scan(braced(self.chars, self.at + 1, 1)) else {
                    return;
                };
                let Some(found) = self.scan(substitutions(&body, 1)) else {
                    return;
                };
                self.out.nested.extend(found);
                self.at = next;
                self.mark(level);
                self.word.text.push_str("${");
                self.word.text.push_str(&body);
                self.word.text.push('}');
            }
            (Some('\''), _) if level == Dyn::Bare => {
                let (text, next) = ansi_c(self.chars, self.at + 1);
                self.at = next;
                self.started = true;
                self.word.text.push_str(&text);
            }
            (Some('"'), _) if level == Dyn::Bare => {
                self.at += 1;
                self.double();
            }
            (Some(c), _) if c.is_ascii_alphanumeric() || "_@*#?$!-".contains(c) => {
                self.mark(level);
                self.push('$');
                self.variable_name(c);
            }
            _ => self.push('$'),
        }
    }

    /// Copies a variable name (or one special or digit character) into the word.
    fn variable_name(&mut self, first: char) {
        self.at += 1;
        self.push(first);
        if !(first.is_ascii_alphabetic() || first == '_') {
            return;
        }
        while let Some(c) = self
            .peek()
            .filter(|c| c.is_ascii_alphanumeric() || *c == '_')
        {
            self.at += 1;
            self.push(c);
        }
    }

    /// A substitution: the script joins the nested list and the word's text.
    fn substituted(&mut self, script: String, level: Dyn) {
        self.mark(level);
        self.word.text.push_str(&script);
        self.out.nested.push(script);
    }

    fn backtick(&mut self, level: Dyn) {
        let (script, next) = backtick_body(self.chars, self.at);
        if next > self.chars.len() || self.chars.get(next - 1) != Some(&'`') {
            self.mark(Dyn::Bare);
            self.out.unbalanced = true;
        }
        self.at = next;
        self.substituted(script, level);
    }

    fn escape(&mut self) {
        if let Some(escaped) = self.peek() {
            self.at += 1;
            if escaped != '\n' {
                self.push(escaped);
            }
        }
    }

    /// `<(...)` or `>(...)`: a process substitution, one word naming a pipe.
    fn process(&mut self) {
        let Some((body, next)) = self.enclosed() else {
            return;
        };
        self.at = next;
        self.substituted(body, Dyn::Quoted);
    }

    /// `((...))` as a command: arithmetic, whose text is no command.
    fn arithmetic(&mut self) {
        let Some((body, next)) = self.enclosed() else {
            return;
        };
        let Some(found) = self.scan(substitutions(&body, 1)) else {
            return;
        };
        self.out.nested.extend(found);
        self.at = skip_char(self.chars, next, ')');
    }

    /// Reads a redirection operator that starts with `first`.
    fn redirect(&mut self, first: char) {
        let fd = self.started
            && self.word.dynamic == Dyn::Static
            && !self.word.text.is_empty()
            && self.word.text.chars().all(|c| c.is_ascii_digit());
        let mut op = if fd {
            self.started = false;
            std::mem::take(&mut self.word).text
        } else {
            self.end_word();
            String::new()
        };
        op.push(first);
        let target = match first {
            '&' => self.output(&mut op),
            '>' => self.output_after(&mut op),
            _ => return self.input(op),
        };
        self.operator(op, target);
    }

    /// The kind of `&>` or `&>>` after the `&`.
    fn output(&mut self, op: &mut String) -> Kind {
        self.take(op, '>');
        self.take(op, '>');
        Kind::Write
    }

    /// The kind of `>`, `>>`, `>|` or `>&` after the first `>`.
    fn output_after(&mut self, op: &mut String) -> Kind {
        if self.take(op, '>') || self.take(op, '|') {
            return Kind::Write;
        }
        if self.take(op, '&') {
            let dup = self.peek().is_some_and(|c| c.is_ascii_digit() || c == '-');
            return if dup { Kind::Redirect } else { Kind::Write };
        }
        Kind::Write
    }

    /// Reads `<`, `<>`, `<&`, `<<<` or a here-document after the first `<`.
    fn input(&mut self, mut op: String) {
        if self.peek() == Some('<') && self.peek_at(1) == Some('<') {
            self.at += 2;
            op.push_str("<<");
            return self.operator(op, Kind::Stdin);
        }
        if self.take(&mut op, '<') {
            let read = delimiter(self.chars, self.at);
            self.at = read.next;
            self.operator(op, Kind::Word);
            let slot = (self.out.commands.len(), self.words.len());
            self.words.push(Tok {
                kind: Kind::Stdin,
                ..Tok::default()
            });
            self.heredocs.push(Heredoc {
                delimiter: read.word,
                strip_tabs: read.strip_tabs,
                expands: read.expands,
                slot,
            });
            return;
        }
        let target = if self.take(&mut op, '>') {
            Kind::Write
        } else if self.take(&mut op, '&') {
            Kind::Redirect
        } else {
            Kind::Read
        };
        self.operator(op, target);
    }

    /// Pushes `want` onto `op` and steps over it when it comes next.
    fn take(&mut self, op: &mut String, want: char) -> bool {
        let found = self.peek() == Some(want);
        if found {
            self.at += 1;
            op.push(want);
        }
        found
    }

    /// Pushes the operator token; the next word is its target of kind `target`.
    fn operator(&mut self, op: String, target: Kind) {
        self.words.push(Tok {
            text: op,
            dynamic: Dyn::Static,
            kind: Kind::Redirect,
        });
        self.target = target;
    }

    /// Reads the bodies of the pending here-documents, which start at the current index.
    fn fill_heredocs(&mut self) {
        for heredoc in std::mem::take(&mut self.heredocs) {
            let (body, next) = body_end(
                self.chars,
                self.at,
                (&heredoc.delimiter, heredoc.strip_tabs),
            );
            self.at = next;
            if heredoc.expands {
                let found = substitutions(&body, 0);
                let found = self.scan(found).unwrap_or_default();
                self.out.nested.extend(found);
            }
            let (command, index) = heredoc.slot;
            let slot = if command < self.out.commands.len() {
                self.out.commands.get_mut(command)
            } else {
                Some(&mut self.words)
            };
            if let Some(tok) = slot.and_then(|words| words.get_mut(index)) {
                tok.text = body;
                if heredoc.expands {
                    tok.dynamic = Dyn::Quoted;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn texts(line: &str) -> Vec<String> {
        lex(line)
            .commands
            .iter()
            .map(|words| {
                words
                    .iter()
                    .map(|tok| tok.text.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect()
    }

    #[test]
    fn redirections_are_tokens_and_do_not_split() {
        let lexed = lex("ls 2>&1 >out &>>log >|f <in 3<>rw");
        let kinds: Vec<(String, Kind)> = lexed.commands[0]
            .iter()
            .map(|tok| (tok.text.clone(), tok.kind))
            .collect();
        assert_eq!(
            kinds,
            [
                ("ls".to_owned(), Kind::Word),
                ("2>&".to_owned(), Kind::Redirect),
                ("1".to_owned(), Kind::Redirect),
                (">".to_owned(), Kind::Redirect),
                ("out".to_owned(), Kind::Write),
                ("&>>".to_owned(), Kind::Redirect),
                ("log".to_owned(), Kind::Write),
                (">|".to_owned(), Kind::Redirect),
                ("f".to_owned(), Kind::Write),
                ("<".to_owned(), Kind::Redirect),
                ("in".to_owned(), Kind::Read),
                ("3<>".to_owned(), Kind::Redirect),
                ("rw".to_owned(), Kind::Write),
            ]
        );
    }

    #[test]
    fn heredocs_attach_their_bodies() {
        let lexed = lex("cat <<-\"E OF\" > f\n\tbody $(x)\n\tE OF\nls");
        assert_eq!(
            texts("cat <<-\"E OF\" > f\n\tbody\n\tE OF\nls"),
            ["cat << body\n > f", "ls"]
        );
        assert_eq!(lexed.nested, Vec::<String>::new());
        let open = lex("cat <<E\n$(gh x)\nE\n");
        assert_eq!(open.nested, ["gh x"]);
        assert_eq!(open.commands[0][2].kind, Kind::Stdin);
    }

    #[test]
    fn dynamic_marks_follow_quoting() {
        let level = |line: &str| lex(line).commands[0][0].dynamic;
        assert_eq!(level("gh"), Dyn::Static);
        assert_eq!(level("$'gh'"), Dyn::Static);
        assert_eq!(level("\"$x\""), Dyn::Quoted);
        assert_eq!(level("g[h]"), Dyn::Quoted);
        assert_eq!(level("$x"), Dyn::Bare);
        assert_eq!(level("{gh,}"), Dyn::Bare);
        assert_eq!(level("'open"), Dyn::Bare);
        assert_eq!(level("{}"), Dyn::Static);
        assert_eq!(lex("$'\\x67h\\u0021'").commands[0][0].text, "gh!");
    }

    #[test]
    fn substitutions_read_quotes_and_heredocs() {
        assert_eq!(lex("echo \"$(echo ')'; gh x)\"").nested, ["echo ')'; gh x"]);
        assert_eq!(
            lex("x \"$(cat <<'E'\ndon't )\nE\n)\"").nested,
            ["cat <<'E'\ndon't )\nE\n"]
        );
        assert_eq!(
            lex("echo ${a:-$(gh x)} $((1<<$(id)))").nested,
            ["gh x", "id"]
        );
        assert_eq!(lex("((x=1<<2))\nls").commands.len(), 1);
    }
}
