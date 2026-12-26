//! Reads the function bodies of a source file as tokens.
//!
//! One small reader serves all languages. It drops comments and white space. It also drops all
//! code outside a function body: two import lists, types, signatures or constant tables look
//! alike and share no logic (R-385).

use std::path::Path;

/// The [`Token::shape`] of each name.
const NAME: u64 = 1;
/// The [`Token::shape`] of each number and string.
const LITERAL: u64 = 2;

/// A longer file is generated, or another project's code in one file.
const MAX_BYTES: usize = 1 << 20;

/// A return type has fewer parts than this. The limit keeps a text with no end of a type fast.
const MAX_TYPE: usize = 200;

/// One token of a function body.
#[derive(Clone, Copy, Debug)]
pub(super) struct Token {
    /// A hash that two tokens share when one can be the other with a new name or value.
    pub(super) shape: u64,
    /// A hash of the text.
    pub(super) text: u64,
    /// The 1-based line.
    pub(super) line: u32,
    /// The number of the function body in the file. A copy never crosses two of them.
    pub(super) body: u32,
}

impl Token {
    /// True for a name, a number or a string.
    pub(super) fn can_differ(self) -> bool {
        self.shape <= LITERAL
    }
}

/// The languages that need their own rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::checks) enum Language {
    Rust,
    Go,
    Python,
    /// JavaScript and TypeScript.
    Script,
    /// Svelte and Vue: only the `<script>` blocks are read.
    Component,
    /// Other languages that put a body in braces.
    Braces,
}

/// The Git path patterns of all files that [`Language::of`] knows.
pub(crate) const PATTERNS: &[&str] = &[
    "*.rs", "*.go", "*.py", "*.pyi", "*.js", "*.jsx", "*.mjs", "*.cjs", "*.ts", "*.tsx", "*.mts",
    "*.cts", "*.svelte", "*.vue", "*.c", "*.h", "*.cc", "*.cpp", "*.hpp", "*.java", "*.cs",
];

impl Language {
    /// The language of `path`, by its extension. `None` for a file that is not compared.
    pub(in crate::checks) fn of(path: &Path) -> Option<Self> {
        match path.extension()?.to_str()? {
            "rs" => Some(Self::Rust),
            "go" => Some(Self::Go),
            "py" | "pyi" => Some(Self::Python),
            "js" | "jsx" | "mjs" | "cjs" | "ts" | "tsx" | "mts" | "cts" => Some(Self::Script),
            "svelte" | "vue" => Some(Self::Component),
            "c" | "h" | "cc" | "cpp" | "hpp" | "java" | "cs" => Some(Self::Braces),
            _ => None,
        }
    }

    fn is_script(self) -> bool {
        matches!(self, Self::Script | Self::Component)
    }

    /// True when a keyword such as `fn` starts each function. In the other languages a body
    /// follows a `)` or a `=>`.
    fn has_keyword(self) -> bool {
        matches!(self, Self::Rust | Self::Go | Self::Python)
    }
}

/// True for a text that is too long to be read here and does not say that a tool wrote it.
/// [`tokens`] gives nothing for it, and that is no answer.
pub(super) fn is_too_long(text: &[u8]) -> bool {
    text.len() > MAX_BYTES && !is_generated(text)
}

/// The tokens of each function body of `text`. Rust test items are left out. A generated file
/// and a file over [`MAX_BYTES`] have none.
pub(super) fn tokens(language: Language, text: &[u8]) -> Vec<Token> {
    if text.len() > MAX_BYTES || is_generated(text) {
        return Vec::new();
    }
    let mut reader = Reader::new(language, text);
    let mut bodies = Bodies::default();
    while let Some(part) = reader.next() {
        if language == Language::Rust && part.text == b"#" {
            match reader.attribute() {
                Attribute::Test => reader.skip_item(),
                Attribute::TestFile if bodies.braces == 0 => return Vec::new(),
                Attribute::TestFile | Attribute::Other => {}
            }
        } else if language == Language::Python {
            bodies.python(&part);
        } else {
            bodies.braces(&part, language);
            if language.is_script() && bodies.open.is_none() && part.text == b")" {
                reader.skip_type();
            }
        }
    }
    bodies.tokens
}

/// The parts of `text`: the code of the product, then the Rust test items, which are empty in
/// other languages. A generated file and a file over [`MAX_BYTES`] have none.
pub(in crate::checks) fn product_and_tests(language: Language, text: &str) -> [Vec<Part<'_>>; 2] {
    let text = text.as_bytes();
    let (mut product, mut tests) = (Vec::new(), Vec::new());
    if text.len() > MAX_BYTES || is_generated(text) {
        return [product, tests];
    }
    let mut reader = Reader::new(language, text);
    let mut test_end = 0;
    while let Some(part) = reader.next() {
        if language == Language::Rust && part.text == b"#" && reader.at > test_end {
            let mut ahead = reader;
            match ahead.attribute() {
                Attribute::Test => ahead.skip_item(),
                Attribute::TestFile => ahead.move_to(text.len()),
                Attribute::Other => ahead.at = 0,
            }
            test_end = test_end.max(ahead.at);
        }
        if reader.at <= test_end {
            tests.push(part);
        } else {
            product.push(part);
        }
    }
    [product, tests]
}

/// True when a comment in the first lines says that a tool wrote the file.
fn is_generated(text: &[u8]) -> bool {
    let head = String::from_utf8_lossy(&text[..text.len().min(1000)]).to_ascii_lowercase();
    head.lines().take(10).any(|line| {
        line.trim_start().starts_with(['/', '#', '*', '<'])
            && [
                "@generated",
                "do not edit",
                "do not modify",
                "automatically generated",
                "auto-generated",
                "autogenerated",
            ]
            .iter()
            .any(|mark| line.contains(mark))
    })
}

/// What one part of the text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Word,
    Literal,
    /// One sign, or `{}`.
    Sign,
}

/// One part of the text, with no comment and no white space.
pub(in crate::checks) struct Part<'a> {
    pub(in crate::checks) text: &'a [u8],
    kind: Kind,
    pub(in crate::checks) line: u32,
    column: usize,
    /// The white space and comments between the part before and this one.
    pub(in crate::checks) gap: &'a str,
    /// True for the first part of a line.
    pub(in crate::checks) first: bool,
}

enum Attribute {
    /// The next item is a test.
    Test,
    /// The file or module that holds the attribute is a test.
    TestFile,
    Other,
}

/// Reads the parts of a text in order.
#[derive(Clone, Copy)]
pub(in crate::checks) struct Reader<'a> {
    text: &'a [u8],
    language: Language,
    at: usize,
    line: u32,
    line_start: usize,
    /// The last part, which decides whether a `/` starts a regular expression.
    last: &'a [u8],
    /// No regular expression starts before this place: a search from an earlier `/` found no end.
    no_regex: usize,
}

impl<'a> Reader<'a> {
    pub(in crate::checks) fn new(language: Language, text: &'a [u8]) -> Self {
        let mut reader = Self {
            text,
            language,
            at: 0,
            line: 1,
            line_start: 0,
            last: b"",
            no_regex: 0,
        };
        if language == Language::Component {
            reader.go_to_script();
        }
        reader
    }

    fn byte(&self, ahead: usize) -> u8 {
        self.text.get(self.at + ahead).copied().unwrap_or(0)
    }

    /// Moves to `end` and counts the lines on the way.
    fn move_to(&mut self, end: usize) {
        let end = end.min(self.text.len());
        for at in self.at..end {
            if self.text[at] == b'\n' {
                self.line += 1;
                self.line_start = at + 1;
            }
        }
        self.at = end;
    }

    /// The end of the next `mark` from `from` on, else the end of the text.
    fn after(&self, from: usize, mark: &[u8]) -> usize {
        let rest = self.text.get(from..).unwrap_or_default();
        rest.windows(mark.len())
            .position(|part| part == mark)
            .map_or(self.text.len(), |at| from + at + mark.len())
    }

    fn line_end(&self) -> usize {
        let rest = self.text[self.at..].iter();
        self.at + rest.take_while(|byte| **byte != b'\n').count()
    }

    /// Moves into the next `<script>` block.
    fn go_to_script(&mut self) {
        let tag = self.after(self.at, b"<script");
        self.move_to(self.after(tag, b">"));
    }

    /// Skips white space and comments.
    fn skip_space(&mut self) {
        while self.at < self.text.len() {
            let end = match (self.byte(0), self.byte(1)) {
                (b'#', _) if self.language == Language::Python => self.line_end(),
                (b'/', b'/') if self.language != Language::Python => self.line_end(),
                (b'/', b'*') if self.language != Language::Python => self.after(self.at + 2, b"*/"),
                (b'<', b'/') if self.language == Language::Component => {
                    if !self.text[self.at..].starts_with(b"</script") {
                        return;
                    }
                    self.go_to_script();
                    continue;
                }
                (byte, _) if byte.is_ascii_whitespace() => self.at + 1,
                _ => return,
            };
            self.move_to(end);
        }
    }

    /// The end of a string, a character or a regular expression that starts here. `None` for
    /// a lifetime, a division or an apostrophe in markup.
    fn literal_end(&mut self) -> Option<usize> {
        let quote = self.byte(0);
        let rust = self.language == Language::Rust;
        match quote {
            // `'a` is a lifetime, `'a'` a character.
            b'\'' if rust && self.byte(1) != b'\\' => {
                let rest = self.text.get(self.at + 1..)?;
                let width =
                    (1..=4).find(|width| rest.get(*width).is_none_or(|b| b & 0xc0 != 0x80))?;
                (rest.get(width) == Some(&b'\'')).then_some(self.at + width + 2)
            }
            b'/' if self.language.is_script() && self.can_start_regex() => {
                let end = self.quoted_end(quote);
                if end.is_none() {
                    self.no_regex = self.line_end();
                }
                end
            }
            b'"' | b'\'' if !rust && self.byte(1) == quote && self.byte(2) == quote => {
                Some(self.after(self.at + 3, &[quote; 3]))
            }
            b'"' | b'\'' | b'`' => self.quoted_end(quote),
            _ => None,
        }
    }

    fn can_start_regex(&self) -> bool {
        let after_arrow = || self.text[..self.at].trim_ascii_end().ends_with(b"=>");
        self.at >= self.no_regex
            && (self.last == b">" && after_arrow()
                || matches!(
                    self.last,
                    b"" | b"return"
                        | b"("
                        | b","
                        | b"="
                        | b":"
                        | b"["
                        | b"!"
                        | b"&"
                        | b"|"
                        | b"?"
                        | b"{"
                        | b";"
                ))
    }

    /// The end of the text that `quote` closes. `None` when the line ends first and the
    /// string cannot hold a line break.
    fn quoted_end(&self, quote: u8) -> Option<usize> {
        let many_lines = quote == b'`' || (quote == b'"' && self.language == Language::Rust);
        let (mut at, mut in_class) = (self.at + 1, false);
        while let Some(byte) = self.text.get(at) {
            match *byte {
                b'\\' if quote != b'`' || self.language != Language::Go => at += 1,
                b'\n' if !many_lines => return None,
                // A `/` in a character class does not close a regular expression.
                b'[' if quote == b'/' => in_class = true,
                b']' => in_class = false,
                byte if byte == quote && !in_class => return Some(at + 1),
                _ => {}
            }
            at += 1;
        }
        None
    }

    /// The end of a Rust raw string whose prefix, such as `br`, ends at `at`.
    fn raw_end(&self, at: usize) -> Option<usize> {
        let marks = self.text[at..]
            .iter()
            .take_while(|byte| **byte == b'#')
            .count();
        if self.text.get(at + marks) != Some(&b'"') {
            return None;
        }
        let mut close = vec![b'#'; marks + 1];
        close[0] = b'"';
        Some(self.after(at + marks + 1, &close))
    }

    /// Reads the attribute after a `#`.
    fn attribute(&mut self) -> Attribute {
        let whole_file = self.byte(0) == b'!';
        if self.byte(usize::from(whole_file)) != b'[' {
            return Attribute::Other;
        }
        let (mut depth, mut test, mut other) = (0, false, false);
        while let Some(part) = self.next() {
            match part.text {
                b"[" => depth += 1,
                b"]" => depth -= 1,
                b"test" => test = true,
                // `cfg_attr(test, ...)` stands on code that is no test.
                b"not" | b"cfg_attr" => other = true,
                _ => {}
            }
            if depth == 0 && part.text != b"!" {
                break;
            }
        }
        match (test && !other, whole_file) {
            (false, _) => Attribute::Other,
            (true, false) => Attribute::Test,
            (true, true) => Attribute::TestFile,
        }
    }

    /// Skips one item: up to its `;` or its last `}`.
    fn skip_item(&mut self) {
        let mut depth = 0;
        loop {
            let before = *self;
            let Some(part) = self.next() else { return };
            match part.text {
                b"(" | b"[" | b"{" => depth += 1,
                b")" | b"]" | b"}" => depth -= 1,
                _ => {}
            }
            if depth < 0 {
                // The bracket closes what holds the item.
                *self = before;
                return;
            }
            if depth == 0 && matches!(part.text, b"}" | b"{}" | b";") {
                return;
            }
        }
    }

    /// Skips the return type after the `)` of a TypeScript function. It can hold braces that open
    /// no body: `: Promise<{ a: A }>`. Stays in place when no type follows.
    fn skip_type(&mut self) {
        let start = *self;
        let (mut depth, mut last): (i32, &[u8]) = (0, b"");
        for _ in 0..MAX_TYPE {
            let before = *self;
            let Some(part) = self.next() else { break };
            if last.is_empty() && part.text != b":" {
                break;
            }
            let ends = match part.text {
                b"{" | b"{}" => !matches!(last, b":" | b"|" | b"&" | b"is"),
                b")" | b"]" | b"}" | b"," | b";" | b"=" => true,
                _ => false,
            };
            if depth == 0 && ends {
                *self = before;
                return;
            }
            match part.text {
                b"(" | b"[" | b"{" | b"<" => depth += 1,
                b")" | b"]" | b"}" => depth -= 1,
                b">" if last != b"=" => depth -= 1,
                _ => {}
            }
            last = part.text;
        }
        *self = start;
    }

    pub(in crate::checks) fn next(&mut self) -> Option<Part<'a>> {
        let line_before = if self.at == 0 { 0 } else { self.line };
        let gap = self.at;
        self.skip_space();
        let start = self.at;
        let first = *self.text.get(start)?;
        let (end, kind) = if is_word(first) {
            let length = self.text[start..]
                .iter()
                .take_while(|byte| is_word(**byte))
                .count();
            let end = start + length;
            let raw = (self.language == Language::Rust
                && matches!(&self.text[start..end], b"r" | b"br" | b"cr"))
            .then(|| self.raw_end(end))
            .flatten();
            match raw {
                Some(raw) => (raw, Kind::Literal),
                None if first.is_ascii_digit() => (end, Kind::Literal),
                None => (end, Kind::Word),
            }
        } else if let Some(end) = self.literal_end() {
            (end.min(self.text.len()), Kind::Literal)
        } else {
            // An empty pair of braces opens no body: Go writes the type `interface{}`.
            let pair = first == b'{' && self.byte(1) == b'}';
            (start + 1 + usize::from(pair), Kind::Sign)
        };
        let part = Part {
            text: &self.text[start..end],
            kind,
            line: self.line,
            column: start - self.line_start,
            gap: std::str::from_utf8(&self.text[gap..start]).unwrap_or_default(),
            first: self.line != line_before,
        };
        self.last = part.text;
        self.move_to(end);
        Some(part)
    }
}

fn is_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') || byte >= 0x80
}

/// Finds the function bodies and keeps their tokens.
#[derive(Default)]
struct Bodies<'a> {
    tokens: Vec<Token>,
    /// The number of open braces, and of open round and square brackets.
    braces: i32,
    brackets: i32,
    /// The column of the first part of the line.
    indent: usize,
    /// A function started and its body did not: the brackets and the indent at its start.
    starts: Option<(i32, usize)>,
    /// The braces of the open body, or in Python the indent of its `def`.
    open: Option<i32>,
    count: u32,
    /// The last part outside a body.
    last: &'a [u8],
}

impl<'a> Bodies<'a> {
    fn python(&mut self, part: &Part<'a>) {
        if part.first {
            self.indent = part.column;
        }
        let column = i32::try_from(part.column).unwrap_or(i32::MAX);
        let closes = matches!(part.text, b")" | b"]" | b"}");
        if part.first && !closes && self.open.is_some_and(|def| column <= def) {
            self.close();
        }
        if self.open.is_some() {
            // A doc string is a comment.
            if !(part.first && part.text.ends_with(b"\"\"\"")) {
                self.keep(part);
            }
            return;
        }
        self.count_brackets(part);
        if part.text == b"def" {
            self.starts = Some((self.brackets, self.indent));
        } else if part.text == b":"
            && let Some((_, def)) = self.starts.take_if(|(at, _)| *at == self.brackets)
        {
            self.open = i32::try_from(def).ok();
        }
    }

    fn braces(&mut self, part: &Part<'a>, language: Language) {
        match part.text {
            b"{" => self.braces += 1,
            b"}" => {
                self.braces -= 1;
                if self.open.is_some_and(|open| self.braces < open) {
                    self.close();
                    return;
                }
            }
            _ => {}
        }
        if self.open.is_some() {
            self.keep(part);
            return;
        }
        self.count_brackets(part);
        let last = std::mem::replace(&mut self.last, part.text);
        let start = Some((self.brackets, 0));
        let keyword = language.has_keyword();
        match part.text {
            // A `fn(u8)` type in a signature starts no function.
            b"fn" | b"func" if keyword => {
                if self.starts.is_none_or(|(at, _)| at >= self.brackets) {
                    self.starts = start;
                }
            }
            b")" if !keyword => self.starts = start,
            b">" if !keyword && last == b"=" => self.starts = start,
            // The `;` of a type such as `[u8; 2]` does not end the signature around it.
            b";" | b"}" => self.starts = self.starts.filter(|(at, _)| *at < self.brackets),
            b"type" if language == Language::Go => self.starts = None,
            // C# writes `where T : class` between the `)` and the body.
            b"=" | b"export" | b"class" | b"enum" | b"interface" | b"struct" | b"type"
                if !keyword && last != b":" =>
            {
                self.starts = None;
            }
            // `call(1), { a: 1 }` and `b: { c: 1 }` are values.
            b"{" if keyword || !matches!(last, b"," | b":") => {
                let starts = self.starts.take_if(|(at, _)| *at == self.brackets);
                self.open = starts.map(|_| self.braces);
            }
            _ => {}
        }
    }

    fn count_brackets(&mut self, part: &Part<'_>) {
        match part.text {
            b"(" | b"[" => self.brackets += 1,
            b")" | b"]" => self.brackets -= 1,
            _ => {}
        }
    }

    fn close(&mut self) {
        (self.open, self.starts) = (None, None);
        self.count += 1;
    }

    fn keep(&mut self, part: &Part<'_>) {
        let text = hash(part.text);
        let shape = match part.kind {
            Kind::Literal => LITERAL,
            Kind::Word if !is_keyword(part.text) => NAME,
            Kind::Word | Kind::Sign => text,
        };
        self.tokens.push(Token {
            shape,
            text,
            line: part.line,
            body: self.count,
        });
    }
}

/// FNV-1a. No outside input picks a table slot with it alone, so it needs no secret key.
fn hash(text: &[u8]) -> u64 {
    text.iter().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The words that a copy keeps when its names change, in all languages together.
#[rustfmt::skip]
fn is_keyword(word: &[u8]) -> bool {
    matches!(
        word,
        b"fn" | b"let" | b"mut" | b"pub" | b"if" | b"else" | b"match" | b"for" | b"in" | b"while"
        | b"loop" | b"return" | b"struct" | b"enum" | b"impl" | b"use" | b"mod" | b"const"
        | b"static" | b"as" | b"ref" | b"self" | b"Self" | b"crate" | b"super" | b"where"
        | b"trait" | b"type" | b"move" | b"break" | b"continue" | b"async" | b"await" | b"true"
        | b"false" | b"Some" | b"None" | b"Ok" | b"Err" | b"def" | b"class" | b"import" | b"from"
        | b"with" | b"try" | b"except" | b"finally" | b"raise" | b"not" | b"and" | b"or" | b"is"
        | b"lambda" | b"yield" | b"function" | b"var" | b"export" | b"default" | b"new" | b"this"
        | b"func" | b"go" | b"defer" | b"switch" | b"case" | b"interface" | b"package" | b"throw"
        | b"catch" | b"null" | b"nil" | b"undefined"
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The text of the body tokens, one string per body.
    fn bodies(language: Language, text: &str) -> Vec<String> {
        let mut found: Vec<(u32, Vec<&str>)> = Vec::new();
        let words: Vec<&str> = text
            .split(|c: char| c.is_whitespace() || "(){};:,.".contains(c))
            .filter(|word| !word.is_empty())
            .collect();
        for token in tokens(language, text.as_bytes()) {
            let word = words
                .iter()
                .find(|word| hash(word.as_bytes()) == token.text);
            if found.last().is_none_or(|(body, _)| *body != token.body) {
                found.push((token.body, Vec::new()));
            }
            found.last_mut().unwrap().1.extend(word);
        }
        found.into_iter().map(|(_, body)| body.join(" ")).collect()
    }

    #[test]
    fn rust_bodies_without_tests_types_and_tables() {
        let text = r##"
            use a::{b, c};
            struct Row { run: fn(u8) -> u8, name: u8 }
            const ROWS: &[Row] = &[Row { run: go, name: 1 }];
            #[derive(Debug)] trait T { fn none(&self) -> [u8; 2]; fn some() { one } }
            fn two<'a>(x: &'a str, y: fn(u8)) { let c = '{'; two('\'', b'}', r#"}"}"#, "\"}") /* } */ }
            #[cfg(test)] use d::{e};
            #[cfg(not(test))] fn three() { three }
            #[tokio::test] async fn four() { four }
            #[cfg(all(test, unix))] #[path = "x.rs"] mod five { fn f() { five } }
            fn six() { #[cfg(test)] { seven } six }
            enum E { A, #[cfg(test)] B }
            fn eight(a: &[u8; 2], r#type: [u8; 3]) -> [u8; 4] { eight }
            #[cfg_attr(test, derive(Debug))] struct F(fn(u8));
            fn nine() { #![cfg_attr(all(test, unix), allow(x))] nine }
        "##;
        assert_eq!(
            bodies(Language::Rust, text),
            [
                "one",
                "let c = two '\\'' b",
                "three",
                "six",
                "eight",
                "nine"
            ]
        );
        let file = "#![cfg(test)]\nfn a() { a }";
        assert_eq!(bodies(Language::Rust, file), Vec::<String>::new());
    }

    #[test]
    fn a_python_body_ends_at_the_next_line_that_is_not_indented() {
        let text = "\
import a
def one(x: dict = {1: 2}) -> list[int]:
    \"\"\"Doc:
    text.\"\"\"
    y = call(
)
    # comment
    return one
class A:
    B = 1
    def two(self): return two
    C = 3
    async def three(self):
        return three
async def four():
    return four
";
        assert_eq!(
            bodies(Language::Python, text),
            [
                "y = call return one",
                "return two",
                "return three",
                "return four"
            ]
        );
    }

    #[test]
    fn a_go_type_with_braces_does_not_open_a_body() {
        let text = "type F func(a int)\ntype S struct { b int }\n\
                    func (s *S) M(f func(int)) (interface{}, error) { return `\\` }\n";
        assert_eq!(bodies(Language::Go, text), ["return `\\`"]);
    }

    #[test]
    fn script_bodies_follow_a_bracket_or_an_arrow() {
        let text = "\
import { a } from 'a';
const T = { one: call(1), two: 2 };
wrap(x)
export default { three: 3 };
const f = (a = 1) => { return /[/}\"]/.test(a) / 2 };
const g = (a) => { b((c) => /}/.test(a)) };
class A { get(): Promise<void> { four } }
";
        assert_eq!(
            bodies(Language::Script, text),
            ["return test a / 2", "b c = test a", "four"]
        );
        let page = "<p on:click={() => { no }}>It's</p>\n<script>\nfunction f() { yes }\n\
                    </script>\n<style>a:not(.b) { color: red }</style>";
        assert_eq!(bodies(Language::Component, page), ["yes"]);
        assert_eq!(tokens(Language::Component, page.as_bytes())[0].line, 3);
    }

    /// The braces of a return type open no body, and the body comes after them.
    #[test]
    fn a_script_type_with_braces_does_not_open_a_body() {
        for returned in [
            "{ a: A }",
            "{}",
            "Promise<{ a: A; b: () => void }>",
            "Map<string, { a: A }>",
            "'x' | { a: A } & B[]",
            "a is { b: B }",
        ] {
            let text = format!(
                "class C {{\n  one(a: A): {returned} {{ one }}\n  two(): {returned};\n}}\n\
                 const f = (a: A): {returned} => {{ three }}\nwrap(a ? b(1) : c < 2, {{ d: 1 }})\n\
                 function g() {{ four }}\n"
            );
            assert_eq!(
                bodies(Language::Script, &text),
                ["one", "three", "four"],
                "{text}"
            );
        }
    }

    #[test]
    fn a_text_that_stops_early_is_read_to_its_end() {
        for text in [
            "fn a() { \"x",
            "fn a() { /* x",
            "fn a() { r#\"x",
            "fn a() { x // y",
            "#[",
            "'",
        ] {
            for language in [
                Language::Rust,
                Language::Python,
                Language::Script,
                Language::Component,
            ] {
                let found = tokens(language, text.as_bytes());
                assert!(found.len() < 9, "{text}");
            }
        }
    }

    #[test]
    fn a_generated_file_has_no_tokens() {
        let text = "// Code generated by x. DO NOT EDIT.\npackage a\nfunc f() { return }\n";
        assert!(tokens(Language::Go, text.as_bytes()).is_empty());
        let own = "package a\nfunc f() { print(\"do not edit\") }\n";
        assert!(!tokens(Language::Go, own.as_bytes()).is_empty());
    }

    #[test]
    fn each_pattern_has_a_language() {
        for pattern in PATTERNS {
            assert!(Language::of(Path::new(pattern)).is_some(), "{pattern}");
        }
    }
}
