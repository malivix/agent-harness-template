//! Reads what the tests of a source file prove: the tests, their assertions and their skips.
//!
//! The reader knows words and brackets, not the grammar. So it needs no parser for each language,
//! and it reads a file that does not compile. It reads test files only, and in Rust also the test
//! code in other files: the same words in the code of a product prove nothing.

use std::path::Path;

use crate::checks::duplicates::code::{Language, Part, Reader};

/// What a [`Proof`] is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum Kind {
    Test,
    Assertion,
    Skip,
}

/// A test, an assertion or a skip.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Proof {
    pub(super) kind: Kind,
    /// The function or test that holds it.
    pub(super) test: String,
    /// The name of the test, or the text without white space and without a failure message.
    pub(super) text: String,
    /// The body of a test, else empty.
    pub(super) body: String,
    pub(super) line: u32,
}

/// The methods of testify and Gomega that compare something. Each can stand behind any name:
/// `s.Equal(...)`, `is.Equal(...)`.
const GO_METHODS: &[&str] = &[
    "Consistently",
    "Contains",
    "ElementsMatch",
    "Empty",
    "Equal",
    "EqualError",
    "EqualValues",
    "Error",
    "ErrorAs",
    "ErrorContains",
    "ErrorIs",
    "Eventually",
    "Exactly",
    "Expect",
    "False",
    "Greater",
    "GreaterOrEqual",
    "InDelta",
    "IsType",
    "JSONEq",
    "Len",
    "Less",
    "LessOrEqual",
    "Nil",
    "NoError",
    "NotContains",
    "NotEmpty",
    "NotEqual",
    "NotNil",
    "NotPanics",
    "NotZero",
    "Panics",
    "Regexp",
    "Subset",
    "True",
    "WithinDuration",
    "Zero",
];

/// The words of an attribute that makes a Rust function a test.
const RUST_TESTS: &[&str] = &[
    "test",
    "rstest",
    "test_case",
    "quickcheck",
    "proptest",
    "proof",
    "wasm_bindgen_test",
];

/// The proofs of the file `source` at `path`, in order. `None` for a file that is no code.
pub(super) fn read(path: &Path, source: &str) -> Option<Vec<Proof>> {
    let language = Language::of(path)?;
    let is_test_file = is_test_file(path, language);
    if !is_test_file && language != Language::Rust {
        return Some(Vec::new());
    }
    let mut reader = Reader::new(language, source.as_bytes());
    let parts: Vec<Part<'_>> = std::iter::from_fn(|| reader.next()).collect();
    let mut file = File {
        language,
        closes: closes(&parts),
        parts,
        found: Vec::new(),
        test: String::new(),
        pending: Vec::new(),
        mark: Mark::None,
        in_item: false,
        until: if is_test_file { usize::MAX } else { 0 },
    };
    let mut at = 0;
    while at < file.parts.len() {
        at = file.read_at(at).max(at + 1);
    }
    Some(file.found)
}

/// True when a word in the name or in a folder of `path` says that it holds tests:
/// `UserTests.cs`, `src/test-utils.ts`, `internal/testutil/a.go`. In JavaScript also `spec`: in
/// other languages a specification can be part of the product.
fn is_test_file(path: &Path, language: Language) -> bool {
    let named = path.with_extension("");
    let is_spec = |name: &std::ffi::OsStr| {
        let last = words(name.to_str().unwrap_or_default()).last();
        last.is_some_and(|word| matches!(&*word.to_ascii_lowercase(), "spec" | "specs"))
    };
    if matches!(language, Language::Script | Language::Component) && named.iter().any(is_spec) {
        return true;
    }
    named.iter().any(|name| {
        let name = name.to_str().unwrap_or_default();
        words(name).any(|word| {
            let word = word.to_ascii_lowercase();
            matches!(
                word.as_str(),
                "test" | "tests" | "testing" | "e2e" | "cy" | "cypress"
            ) || matches!(word.as_str(), "conftest" | "testutil" | "testutils")
                || matches!(word.as_str(), "testhelper" | "testhelpers" | "testlib")
        })
    })
}

/// The words of a file name: `A.Tests`, `user_test` and `UserTest` hold `test` or `tests`.
pub(in crate::checks) fn words(name: &str) -> impl Iterator<Item = &str> {
    let is_upper = |at: usize| name.as_bytes().get(at).is_some_and(u8::is_ascii_uppercase);
    let is_lower = |at: usize| name.as_bytes().get(at).is_some_and(u8::is_ascii_lowercase);
    let mut from = 0;
    let mut places = (1..name.len())
        .filter(move |at| is_upper(*at) && (is_lower(at - 1) || is_lower(at + 1)))
        .chain([name.len()]);
    std::iter::from_fn(move || {
        let to = places.next()?;
        let part = name.get(from..to).unwrap_or_default();
        from = to;
        Some(part)
    })
    .flat_map(|part| part.split(|letter: char| !letter.is_alphanumeric()))
}

/// For each part the place of the bracket that closes it, else the place itself.
pub(in crate::checks) fn closes(parts: &[Part<'_>]) -> Vec<usize> {
    let mut places: Vec<usize> = (0..parts.len()).collect();
    let mut open = Vec::new();
    for (at, part) in parts.iter().enumerate() {
        match step(std::str::from_utf8(part.text).unwrap_or_default()) {
            1 => open.push(at),
            -1 => {
                if let Some(start) = open.pop() {
                    places[start] = at;
                }
            }
            _ => {}
        }
    }
    for start in open {
        places[start] = parts.len();
    }
    places
}

/// What the attributes above a Rust item say.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    None,
    /// `#[cfg(test)]`: a module or helper that only tests use.
    Helper,
    /// `#[test]`.
    Test,
}

struct File<'a> {
    language: Language,
    parts: Vec<Part<'a>>,
    closes: Vec<usize>,
    found: Vec<Proof>,
    /// The function or test around the current part.
    test: String,
    /// What stands above the next function and belongs to it.
    pending: Vec<(Kind, String, u32)>,
    mark: Mark,
    /// The keyword of the item below the mark is read.
    in_item: bool,
    /// The parts before this place are test code.
    until: usize,
}

impl File<'_> {
    fn text(&self, at: usize) -> &str {
        let part = self.parts.get(at).map_or(&b""[..], |part| part.text);
        std::str::from_utf8(part).unwrap_or_default()
    }

    fn line(&self, at: usize) -> u32 {
        self.parts.get(at).map_or(0, |part| part.line)
    }

    /// The place of the bracket that closes the one at `open`, else the end of the file.
    fn close(&self, open: usize) -> usize {
        self.closes.get(open).copied().unwrap_or(self.parts.len())
    }

    /// The parts from `from` to `to` with a space between two words only. What a formatter
    /// changes is left out: a comma before a bracket that closes, and the kind of the quotes.
    fn joined(&self, from: usize, to: usize) -> String {
        let mut text = String::new();
        let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80;
        let one_quote = !matches!(self.language, Language::Rust | Language::Go);
        for at in from..to.min(self.parts.len()) {
            let part = self.text(at);
            if matches!(part, ")" | "]" | "}") && text.ends_with(',') {
                text.pop();
            }
            if text.bytes().last().is_some_and(is_word) && part.bytes().next().is_some_and(is_word)
            {
                text.push(' ');
            }
            let inner = part
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''));
            match inner.filter(|inner| one_quote && !inner.contains('"')) {
                Some(inner) => text.extend(["\"", inner, "\""]),
                None => text.push_str(part),
            }
        }
        text.trim_end_matches(',').to_owned()
    }

    fn add(&mut self, kind: Kind, text: String, at: usize) {
        let (test, line) = (self.test.clone(), self.line(at));
        self.found.push(Proof {
            kind,
            test,
            text,
            body: String::new(),
            line,
        });
    }

    /// Reads the part at `at` and returns the place after what it read.
    fn read_at(&mut self, at: usize) -> usize {
        match self.language {
            Language::Rust => self.rust(at),
            Language::Python => self.python(at),
            Language::Go => self.go(at),
            Language::Script | Language::Component => self.script(at),
            Language::Braces => self.check(at),
        }
    }

    fn rust(&mut self, at: usize) -> usize {
        match self.text(at) {
            "#" => return self.attribute(at),
            // `fn(u8) -> u8` is a type.
            "fn" if self.text(at + 1) != "(" => {
                self.in_item = true;
                return self.function(at);
            }
            "mod" | "impl" | "struct" | "enum" | "trait" | "use" | "type" => self.in_item = true,
            // The parameters and types of the item: `-> [u8; 4]`.
            "(" | "[" if self.mark != Mark::None => return self.close(at) + 1,
            // A field, a variant, an argument or an arm of `match` ends here.
            "," | ")" | "}" if !self.in_item => self.mark = Mark::None,
            "{" | "{}" | ";" => {
                if self.mark != Mark::None && self.text(at) == "{" {
                    self.until = self.until.max(self.close(at));
                }
                self.mark = Mark::None;
                self.in_item = false;
                self.pending.clear();
            }
            name if at < self.until && name.contains("assert") && self.text(at + 1) == "!" => {
                return self.macro_at(at);
            }
            _ => {}
        }
        at + 1
    }

    fn python(&mut self, at: usize) -> usize {
        let next = self.text(at + 1);
        match self.text(at) {
            "def" => self.function(at),
            "assert" => {
                let end = self.line_end(at + 1);
                let message = self.comma(at + 1, end, 1);
                let text = format!("assert {}", self.joined(at + 1, message));
                self.add(Kind::Assertion, text, at);
                end
            }
            // `with pytest.raises(ValueError, match="x") as error:`
            "raises" | "warns" if next == "(" => {
                let end = self.close(at + 1) + 1;
                self.add(Kind::Assertion, self.joined(at, end), at);
                end
            }
            "skip" | "skipif" | "skipIf" | "skipUnless" | "skipTest" | "xfail"
                if self.is_after_dot(at) =>
            {
                let word = self.text(at).to_owned();
                let line = (0..=at).rev().find(|place| self.parts[*place].first);
                if line.is_some_and(|line| self.text(line) == "@") {
                    self.pending.push((Kind::Skip, word, self.line(at)));
                } else {
                    self.add(Kind::Skip, word, at);
                }
                at + 1
            }
            _ => self.check(at),
        }
    }

    fn go(&mut self, at: usize) -> usize {
        let starts = self.parts[at].first || (at > 0 && matches!(self.text(at - 1), "{" | ";"));
        if starts && self.is_go_check(at) {
            let end = self.line_end(at + 1);
            self.add(Kind::Assertion, self.joined(at, end), at);
            return end;
        }
        match self.text(at) {
            "func" => self.function(at),
            "if" => self.condition(at),
            word @ ("Skip" | "Skipf" | "SkipNow") if self.is_after_dot(at) => {
                let text = format!("{}.{word}", self.text(at.saturating_sub(2)));
                self.add(Kind::Skip, text, at);
                at + 1
            }
            _ => self.check(at),
        }
    }

    fn script(&mut self, at: usize) -> usize {
        let word = self.text(at);
        let after_dot = self.is_after_dot(at);
        if after_dot && word == "skip" && self.text(at + 1) == "(" {
            // `t.skip()` of node:test, `this.skip()` of Mocha.
            let holder = self.text(at.saturating_sub(2));
            if matches!(holder, "t" | "this" | "ctx" | "context") {
                self.add(Kind::Skip, format!("{holder}.skip"), at);
            }
            return at + 1;
        }
        if !after_dot && is_block(word) {
            return self.block(at);
        }
        self.check(at)
    }

    /// The call at `at`, when its name says that it asserts.
    fn check(&mut self, at: usize) -> usize {
        let word = self.text(at);
        let is_name = word.starts_with("assert")
            || word.starts_with("Assert")
            || match self.language {
                Language::Go => word == "require",
                Language::Script | Language::Component => word == "expect",
                Language::Rust | Language::Python | Language::Braces => false,
            };
        // `assert.New(t)` compares nothing.
        let is_call = matches!(self.text(at + 1), "(" | "." | "<") && self.text(at + 2) != "New";
        if !is_name || !is_call {
            return at + 1;
        }
        let end = self.line_end(at + 1);
        self.add(Kind::Assertion, self.joined(at, end), at);
        end
    }

    fn is_after_dot(&self, at: usize) -> bool {
        at > 0 && self.text(at - 1) == "."
    }

    /// The Rust attribute at `at`.
    fn attribute(&mut self, at: usize) -> usize {
        let whole_file = self.text(at + 1) == "!";
        let open = at + 1 + usize::from(whole_file);
        if self.text(open) != "[" {
            return at + 1;
        }
        let end = self.close(open);
        let has = |word: &str| (open..end).any(|place| self.text(place) == word);
        // `not(test)`, `not(any(test, feature = "mock"))`
        let is_not_test = (open..end).any(|place| {
            self.text(place) == "not"
                && (place..self.close(place + 1)).any(|inner| self.text(inner) == "test")
        });
        let is_cfg = self.text(open + 1) == "cfg";
        let is_cfg_attr = self.text(open + 1) == "cfg_attr";
        let mark = if is_cfg && has("test") && !is_not_test {
            Mark::Helper
        } else if !is_cfg && !is_cfg_attr && RUST_TESTS.iter().any(|word| has(word)) {
            Mark::Test
        } else {
            Mark::None
        };
        let kind = if has("ignore") || (is_cfg && mark == Mark::None) {
            Some(Kind::Skip)
        } else {
            has("should_panic").then_some(Kind::Assertion)
        };
        if let Some(kind) = kind {
            let text = format!("#{}]", self.joined(open, end));
            self.pending.push((kind, text, self.line(at)));
        }
        if whole_file && mark == Mark::Helper {
            self.until = usize::MAX;
        } else if mark != Mark::None && self.mark != Mark::Test {
            self.mark = mark;
            self.in_item = false;
        }
        end + 1
    }

    /// The function whose keyword is at `at`.
    fn function(&mut self, at: usize) -> usize {
        // Go writes the receiver of a method before the name.
        let name = match self.text(at + 1) {
            "(" => self.close(at + 1) + 1,
            _ => at + 1,
        };
        // `t.Run("x", func(t *testing.T) { ... })`: a function without a name is a part of the
        // test around it.
        if name > at + 1 && self.text(name + 1) != "(" {
            return at + 1;
        }
        self.test = self.text(name).to_owned();
        let is_test = match self.language {
            Language::Rust => self.mark == Mark::Test,
            Language::Go => self.test.starts_with("Test"),
            Language::Python | Language::Script | Language::Component | Language::Braces => {
                self.test.starts_with("test")
            }
        };
        if is_test {
            self.add_test(at, name + 1, self.body_end(name + 1));
        }
        for (kind, text, line) in std::mem::take(&mut self.pending) {
            if is_test || self.language != Language::Rust {
                let test = self.test.clone();
                self.found.push(Proof {
                    kind,
                    test,
                    text,
                    body: String::new(),
                    line,
                });
            }
        }
        name + 1
    }

    /// The test `self.test` at `at`, whose parameters and body stand between `from` and `end`.
    fn add_test(&mut self, at: usize, from: usize, end: usize) {
        let body = self.joined(from, end);
        self.found.push(Proof {
            kind: Kind::Test,
            test: self.test.clone(),
            text: self.test.clone(),
            body,
            line: self.line(at),
        });
    }

    /// The end of the body of the function whose name ends before `from`. In Python the next
    /// function, class or decorator ends it.
    fn body_end(&self, from: usize) -> usize {
        let mut at = from;
        while at < self.parts.len() {
            let word = self.text(at);
            let is_next = matches!(word, "def" | "class" | "@" | "async") && self.parts[at].first;
            match self.language {
                Language::Python if is_next => return at,
                Language::Python => at += 1,
                Language::Rust
                | Language::Go
                | Language::Script
                | Language::Component
                | Language::Braces => {
                    let end = self.close(at);
                    if matches!(word, "{" | "{}" | ";") {
                        return end;
                    }
                    at = end + 1;
                }
            }
        }
        at
    }

    /// A JavaScript test or group of tests: `it("adds", ...)`, `test.skip("adds", ...)`,
    /// `it.each(rows)("adds", ...)`.
    fn block(&mut self, at: usize) -> usize {
        let mut call = self.text(at).to_owned();
        let mut skip = call.starts_with('x');
        let mut is_group = call.ends_with("describe");
        let mut open = at + 1;
        while self.text(open) == "." {
            let part = self.text(open + 1).to_owned();
            skip |= matches!(
                part.as_str(),
                "skip" | "only" | "todo" | "skipIf" | "runIf" | "fails" | "fail" | "fixme"
            );
            is_group |= part == "describe";
            call.extend([".", &part]);
            open += 2;
            // The name stands in the next call.
            if matches!(part.as_str(), "each" | "for" | "skipIf" | "runIf") {
                let from = open;
                open = match self.text(from) {
                    "(" => self.close(from) + 1,
                    table => from + usize::from(table.starts_with('`')),
                };
                if part.ends_with("If") {
                    call.push_str(&self.joined(from, open));
                }
            }
        }
        if self.text(open) != "(" {
            return at + 1;
        }
        let name = self.text(open + 1);
        if !name.starts_with(['"', '\'', '`']) {
            // `test.skip(isMobile, "why")` in the body of a Playwright test.
            if skip {
                call.push_str(&self.joined(open, self.close(open) + 1));
                self.add(Kind::Skip, call, at);
            }
            return at + 1;
        }
        self.test = name[1..].trim_end_matches(['"', '\'', '`']).to_owned();
        if !is_group {
            self.add_test(at, open + 2, self.close(open));
        }
        // `it("adds", { skip: true }, ...)`
        let options = open + 3;
        if self.text(options - 1) == "," && self.text(options) == "{" {
            let end = self.close(options);
            let is_set = |place: usize| {
                matches!(self.text(place), "skip" | "todo" | "only")
                    && self.text(place + 1) == ":"
                    && self.text(place + 2) != "false"
            };
            if (options..end).any(is_set) {
                skip = true;
                call.push_str(&self.joined(options, end + 1));
            }
        }
        if skip {
            self.add(Kind::Skip, call, at);
        }
        open + 2
    }

    /// The Rust macro call at `at`, without the arguments that only describe the failure.
    fn macro_at(&mut self, at: usize) -> usize {
        let name = self.text(at).to_owned();
        let compared = match name.trim_start_matches("debug_") {
            "assert" => 1,
            "assert_eq" | "assert_ne" | "assert_matches" => 2,
            _ => usize::MAX,
        };
        let end = self.close(at + 2);
        let message = self.comma(at + 3, end, compared);
        let text = format!("{name}!({})", self.joined(at + 3, message));
        self.add(Kind::Assertion, text, at);
        end + 1
    }

    /// True for a statement of testify or Gomega: `s.Require().Equal(2, f(1))`.
    fn is_go_check(&self, at: usize) -> bool {
        let mut place = at;
        loop {
            let (word, is_call) = (self.text(place), self.text(place + 1) == "(");
            // `t.Error("x")` only reports. The `if` around it compares.
            let reports = word == "Error" && matches!(self.text(at), "t" | "b" | "f" | "tb");
            if is_call && !reports && GO_METHODS.contains(&word) {
                return true;
            }
            let after = if is_call {
                self.close(place + 1) + 1
            } else {
                place + 1
            };
            if self.text(after) != "." {
                return false;
            }
            place = after + 1;
        }
    }

    /// The Go form `if got != want { t.Errorf(...) }`.
    fn condition(&mut self, at: usize) -> usize {
        let mut open = at + 1;
        while open < self.parts.len() && self.text(open) != "{" {
            open = self.close(open) + 1;
        }
        let end = self.close(open);
        let mut place = open + 1;
        while place < end {
            let fails = matches!(
                self.text(place),
                "Error" | "Errorf" | "Fatal" | "Fatalf" | "Fail" | "FailNow"
            );
            if fails && self.is_after_dot(place) && self.text(place + 1) == "(" {
                let text = format!("if {}", self.joined(at + 1, open));
                self.add(Kind::Assertion, text, at);
                break;
            }
            place = self.close(place) + 1;
        }
        at + 1
    }

    /// The place of the comma number `count` between `from` and `end`, outside brackets.
    fn comma(&self, from: usize, end: usize, count: usize) -> usize {
        let (mut depth, mut angle, mut commas) = (0_i32, 0_i32, 0);
        for at in from..end {
            let part = self.text(at);
            depth += step(part);
            match part {
                // `HashMap::<_, _>`: a comma between types separates no arguments.
                "<" if angle > 0 || (at > from && self.text(at - 1) == ":") => angle += 1,
                ">" if angle > 0 => angle -= 1,
                "," if depth == 0 && angle == 0 => commas += 1,
                _ => {}
            }
            if commas == count {
                return at;
            }
        }
        end
    }

    /// The end of the statement that `from` continues: a new line outside brackets, a `;` or the
    /// bracket that closes what holds it.
    fn line_end(&self, from: usize) -> usize {
        let mut depth = 0_i32;
        for at in from..self.parts.len() {
            let part = self.text(at);
            let is_new_line = self.parts[at].first && !matches!(part, "." | ")" | "]" | "}");
            if depth == 0 && (part == ";" || is_new_line) {
                return at;
            }
            depth += step(part);
            if depth < 0 {
                return at;
            }
        }
        self.parts.len()
    }
}

/// How much `part` changes the depth of the brackets.
fn step(part: &str) -> i32 {
    match part {
        "(" | "[" | "{" => 1,
        ")" | "]" | "}" => -1,
        _ => 0,
    }
}

/// True for the name of a JavaScript test or group of tests.
fn is_block(word: &str) -> bool {
    matches!(
        word,
        "it" | "test" | "describe" | "xit" | "xtest" | "xdescribe"
    )
}
