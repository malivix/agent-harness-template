//! What the tests of one file check, from one pass over its tokens.

use std::collections::{BTreeMap, BTreeSet};

use super::super::marks::code::Code;
use super::words::{self, Reach, Skip};
use crate::engine::facts::{
    ArgumentMark, CallMark, FileText, FunctionFlags, FunctionMark, ItemKind, Keyword, Operator,
    PathClass, SourceLanguage, TokenKind, Tokens,
};

/// How much a caller wants to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Detail {
    /// All but the bodies.
    Short,
    /// The bodies of the tests too.
    Bodies,
}

/// What a block is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Role {
    /// A function in test code.
    #[default]
    Helper,
    Test,
    /// It only holds tests: `describe`, a class in Python, and the top.
    Group,
}

/// A test, a group of tests, a function in test code, or the top of a test file.
#[derive(Debug, Default)]
pub(super) struct Block<'a> {
    /// The name of the function, or the title of a test in JavaScript. Empty for the top.
    pub(super) name: String,
    pub(super) role: Role,
    /// Something in it can fail, also when it is no comparison.
    pub(super) can_fail: bool,
    /// Its first and its last token.
    pub(super) span: (u32, u32),
    /// Its text without its name.
    pub(super) body: String,
    /// The comparisons, each with its first token.
    pub(super) checks: Vec<(String, u32)>,
    pub(super) skips: Vec<(Skip, u32)>,
    /// What it calls, while nothing in it can fail.
    pub(super) calls: BTreeSet<Called<'a>>,
    /// The names of all that a test calls, each with whether a call of it stands outside of the
    /// checks. Only with [`Detail::Bodies`].
    pub(super) uses: BTreeMap<&'a str, bool>,
    /// How deep the statements in it stand.
    depth: u32,
    /// A `return` stands before the current token.
    returns: bool,
}

/// A function that a test or a helper calls.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Called<'a> {
    pub(super) name: &'a str,
    /// It can stand in another folder: the file imports it, or it is a method of `self`. The type
    /// of any other object is not known, so its methods are looked for only nearby.
    pub(super) is_far: bool,
}

/// The blocks of `file` in the order of the text, the top first. Empty for a file without test
/// code.
pub(super) fn blocks<'a>(file: &'a FileText<'a>, detail: Detail) -> Vec<Block<'a>> {
    let is_test_file = file.file.class == PathClass::Test || helps_tests(file);
    let functions = &file.tree.functions;
    let is_test_code = |own: &FunctionMark| own.flags.has(FunctionFlags::TEST);
    let has_tests = file.language == SourceLanguage::Rust && functions.iter().any(is_test_code);
    if !is_test_file && !has_tests {
        return Vec::new();
    }
    let classes = file.tree.items.iter();
    let classes = classes.filter(|own| own.kind == ItemKind::Type);
    let mut pass = Pass {
        code: Code::new(file),
        is_test_file,
        detail,
        found: vec![Block {
            role: Role::Group,
            ..Block::default()
        }],
        open: Vec::new(),
        of_function: vec![None; functions.len()],
        classes: classes.map(|own| (own.name, own.span.last)).collect(),
        above: Vec::new(),
        statement: 0,
        depth: 0,
        statement_depth: 0,
        reported: 0,
        checked: Vec::new(),
    };
    // The top holds all others.
    pass.found[0].span.1 = u32::try_from(file.tokens.len()).unwrap_or(u32::MAX);
    pass.run();
    pass.calls();
    pass.found
}

/// True for a file outside of the tests that imports what runs them: the helpers that a project shares
/// between its tests stand in a package of their own.
fn helps_tests(file: &FileText<'_>) -> bool {
    let tree = file.tree;
    let mut paths = tree
        .imports
        .iter()
        .filter_map(|own| own.path.of(&tree.segments).first());
    paths.any(|&token| {
        let own = file.tokens.text(token, file.text);
        let own = std::str::from_utf8(own).unwrap_or_default();
        words::RUNNERS.contains(&own.trim_matches(['"', '\'', '`']))
    })
}

struct Pass<'a> {
    code: Code<'a>,
    is_test_file: bool,
    detail: Detail,
    found: Vec<Block<'a>>,
    /// The blocks around the current token, by their place in `found`.
    open: Vec<usize>,
    /// The block of each function of the tree.
    of_function: Vec<Option<usize>>,
    /// The last token of each type, by the token of its name.
    classes: BTreeMap<u32, u32>,
    /// Skips in the decorators above the next function or class.
    above: Vec<(Skip, u32)>,
    /// The first token of the current statement.
    statement: u32,
    /// How many brackets and indents are open.
    depth: u32,
    /// The same at the start of the statement.
    statement_depth: u32,
    /// The end of the last `if` in Go that is a check, with all that it reports.
    reported: u32,
    /// The first token of each check and the one behind it, in the order of the text.
    checked: Vec<(u32, u32)>,
}

impl<'a> Pass<'a> {
    fn run(&mut self) {
        let end = u32::try_from(self.code.file.tokens.len()).unwrap_or(u32::MAX);
        let mut order: Vec<usize> = (0..self.code.file.tree.functions.len()).collect();
        order.sort_by_key(|&row| self.code.file.tree.functions[row].span.first);
        let mut next = order.into_iter().peekable();
        let mut at = 0;
        while at < end {
            while let Some(&own) = self.open.last()
                && self.found[own].span.1 < at
            {
                self.open.pop();
            }
            while let Some(row) =
                next.next_if(|&row| self.code.file.tree.functions[row].span.first <= at)
            {
                self.function(row, at);
            }
            let after = if self.is_test_file || !self.open.is_empty() {
                self.read(at).max(at + 1)
            } else {
                at + 1
            };
            self.count(at, after);
            at = after;
        }
    }

    /// Follows the brackets and the statements. A jump goes only over whole brackets.
    fn count(&mut self, at: u32, after: u32) {
        if after > at + 1 {
            return;
        }
        let operator = self.code.operator(at);
        let kind = self.code.kind(at);
        let opens = matches!(
            operator,
            Some(Operator::ParenOpen | Operator::BracketOpen | Operator::BraceOpen)
        );
        if opens || kind == TokenKind::Indent {
            self.depth += 1;
        }
        if operator.is_some_and(Operator::is_closing) || kind == TokenKind::Dedent {
            self.depth = self.depth.saturating_sub(1);
        }
        let ends = matches!(
            operator,
            Some(Operator::Semicolon | Operator::BraceOpen | Operator::BraceClose)
        );
        if ends
            || matches!(
                kind,
                TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent
            )
        {
            (self.statement, self.statement_depth) = (after, self.depth);
        }
    }

    fn is_after_dot(&self, at: u32) -> bool {
        at > 0
            && (self.code.is(at - 1, Operator::Dot) || self.code.is(at - 1, Operator::OptionalDot))
    }

    /// The tokens from `from` up to `to`, with a space only between two words. What a formatter
    /// changes is left out: a comma before a closing bracket, and the kind of the quotes.
    fn joined(&self, from: u32, to: u32) -> String {
        let is_word = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte >= 0x80;
        let has_one_quote = !matches!(
            self.code.file.language,
            SourceLanguage::Rust | SourceLanguage::Go
        );
        let mut text = String::new();
        for at in from..to {
            let part = match self.code.kind(at) {
                TokenKind::LineEnd => ";",
                TokenKind::Indent => "{",
                TokenKind::Dedent => "}",
                TokenKind::Name
                | TokenKind::Keyword
                | TokenKind::Number
                | TokenKind::Text
                | TokenKind::Operator
                | TokenKind::Lifetime
                | TokenKind::TemplateStart
                | TokenKind::TemplateEnd
                | TokenKind::Markup
                | TokenKind::End => self.code.text(at),
            };
            if self.code.operator(at).is_some_and(Operator::is_closing) && text.ends_with(',') {
                text.pop();
            }
            let touches = text.bytes().last().is_some_and(is_word)
                && part.bytes().next().is_some_and(is_word);
            if touches {
                text.push(' ');
            }
            let inner = part
                .strip_prefix('\'')
                .and_then(|rest| rest.strip_suffix('\''));
            match inner.filter(|inner| has_one_quote && !inner.contains('"')) {
                Some(inner) => text.extend(["\"", inner, "\""]),
                None => text.push_str(part),
            }
        }
        text.truncate(text.trim_end_matches([',', ';']).len());
        text
    }

    /// The function `row`, whose first token is `at`. One that an assertion holds is left out.
    fn function(&mut self, row: usize, at: u32) {
        let mark = self.code.file.tree.functions[row];
        let is_test_code = self.is_test_file || mark.flags.has(FunctionFlags::TEST);
        if mark.span.first < at || !is_test_code {
            self.above.clear();
            return;
        }
        let name = self.code.text(mark.name);
        let mut block = Block {
            name: name.to_owned(),
            span: (at, mark.span.last),
            skips: std::mem::take(&mut self.above),
            depth: self.depth + 1,
            ..Block::default()
        };
        let is_test = match self.code.file.language {
            SourceLanguage::Rust => self.attributes(at, &mut block),
            SourceLanguage::Go => {
                mark.flags.has(FunctionFlags::TEST)
                    // `TestMain` sets up a package.
                    && name != "TestMain"
                    && (name.starts_with("Test") || name.starts_with("Fuzz"))
            }
            SourceLanguage::Python => mark.flags.has(FunctionFlags::TEST),
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                false
            }
        };
        if is_test {
            block.role = Role::Test;
        }
        if self.code.file.language == SourceLanguage::Rust && block.role != Role::Test {
            // `#[cfg(unix)]` above a helper says nothing about a test.
            block.skips.clear();
        }
        // `fn parses() -> Result<(), Error> { parse("a") }` fails by what it returns.
        block.can_fail |= match self.code.file.language {
            SourceLanguage::Rust => block.role == Role::Test && mark.result.is_some(),
            // Any input that ends the program is what a fuzz test looks for.
            SourceLanguage::Go => block.role == Role::Test && name.starts_with("Fuzz"),
            SourceLanguage::Python
            | SourceLanguage::TypeScript
            | SourceLanguage::Script
            | SourceLanguage::JavaScript => false,
        };
        self.of_function[row] = Some(self.found.len());
        self.start(block, mark.name + 1);
    }

    /// A class in Python. A skip above it takes out all of its tests.
    fn class(&mut self, at: u32) {
        let Some(&last) = self.classes.get(&(at + 1)) else {
            return;
        };
        let block = Block {
            name: self.code.text(at + 1).to_owned(),
            role: Role::Group,
            span: (at, last),
            skips: std::mem::take(&mut self.above),
            depth: self.depth + 1,
            ..Block::default()
        };
        self.start(block, at);
    }

    fn start(&mut self, mut block: Block<'a>, body: u32) {
        if self.detail == Detail::Bodies && block.role == Role::Test {
            block.body = self.joined(body, block.span.1 + 1);
        }
        self.open.push(self.found.len());
        self.found.push(block);
    }

    /// Reads the attributes that end before `at`. True when one of them makes a test.
    fn attributes(&self, at: u32, block: &mut Block<'a>) -> bool {
        let mut is_test = false;
        let mut end = at;
        while let Some(last) = end.checked_sub(1)
            && self.code.is(last, Operator::BracketClose)
        {
            let open = self.code.file.tokens.mate[last as usize];
            let Some(hash) = open.checked_sub(1).filter(|&hash| {
                open != Tokens::NONE && open < last && self.code.is(hash, Operator::Hash)
            }) else {
                break;
            };
            let has = |words: &[&str]| (open..last).any(|own| words.contains(&self.code.text(own)));
            let form = self.code.text(open + 1);
            let is_condition = matches!(form, "cfg" | "cfg_attr");
            is_test |= !is_condition && has(words::RUST_TESTS);
            if has(&["ignore"]) || (form == "cfg" && !has(&["test"])) {
                let text = format!("#{}", self.joined(open, last + 1));
                let reach = Reach::from(!is_condition);
                block.skips.push((Skip { text, reach }, hash));
            } else if has(&["should_panic"]) {
                let text = format!("#{}", self.joined(open, last + 1));
                block.checks.push((text, hash));
                block.can_fail = true;
            }
            end = hash;
        }
        is_test
    }

    /// The test around the current token, else the innermost block.
    fn current(&self) -> usize {
        let mut all = self.open.iter().copied();
        let test = all.find(|&own| self.found[own].role == Role::Test);
        test.or(self.open.last().copied()).unwrap_or(0)
    }

    fn check(&mut self, text: String, (at, end): (u32, u32)) {
        let own = self.current();
        self.found[own].checks.push((text, at));
        self.checked.push((at, end));
        self.can_fail();
    }

    fn can_fail(&mut self) {
        let own = self.current();
        self.found[own].can_fail = true;
    }

    fn skip(&mut self, skip: Skip, at: u32) {
        let own = self.current();
        self.found[own].skips.push((skip, at));
    }

    /// Reads what starts at `at` and returns the token after it.
    fn read(&mut self, at: u32) -> u32 {
        match self.code.keyword(at) {
            Some(Keyword::Raise | Keyword::Throw) => self.can_fail(),
            Some(Keyword::Return) => {
                let own = self.open.last().copied().unwrap_or(0);
                self.found[own].returns = true;
            }
            _ => {}
        }
        match self.code.file.language {
            SourceLanguage::Rust => self.rust(at),
            SourceLanguage::Python => self.python(at),
            SourceLanguage::Go => self.go(at),
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                self.script(at)
            }
        }
    }

    /// A macro with `assert` in its name, without the arguments that only describe the failure.
    fn rust(&mut self, at: u32) -> u32 {
        if self.code.is(at, Operator::Question) {
            self.can_fail();
        }
        let name = self.code.text(at);
        let is_macro = self.code.kind(at) == TokenKind::Name && self.code.is(at + 1, Operator::Not);
        let end = self.code.close(at + 2);
        if !is_macro || !name.contains("assert") || end == at + 2 {
            return at + 1;
        }
        let compared = match name.trim_start_matches("debug_") {
            "assert" => 1,
            "assert_eq" | "assert_ne" | "assert_matches" => 2,
            _ => usize::MAX,
        };
        let text = self.joined(at + 3, self.comma(at + 3, end, compared));
        self.check(format!("{name}!({text})"), (at, end));
        end + 1
    }

    fn python(&mut self, at: u32) -> u32 {
        if self.code.keyword(at) == Some(Keyword::Class) {
            self.class(at);
        }
        if self.code.keyword(at) == Some(Keyword::Assert) {
            let end = self.statement_end(at + 1);
            let comma = self.comma(at + 1, end, 1);
            // A formatter adds and removes the brackets around a long comparison.
            let is_wrapped = self.code.is(at + 1, Operator::ParenOpen)
                && self.code.close(at + 1) + 1 == comma
                && self.comma(at + 2, comma - 1, 1) == comma - 1;
            let around = u32::from(is_wrapped);
            let text = self.joined(at + 1 + around, comma - around);
            self.check(format!("assert {text}"), (at, end));
            return end;
        }
        // `with expectation:`, where a table gives what the test has to raise.
        if self.code.keyword(at) == Some(Keyword::With) && words::may_fail(self.code.text(at + 1)) {
            self.can_fail();
        }
        let word = self.code.text(at);
        let end = self.code.close(at + 1);
        if matches!(word, "raises" | "warns") && end > at + 1 {
            self.check(self.joined(at, end + 1), (at, end + 1));
            return end + 1;
        }
        // `player.skip()` is a call of the product.
        let is_known = !matches!(word, "skip" | "xfail")
            || matches!(
                self.code.text(at.saturating_sub(2)),
                "mark" | "pytest" | "unittest"
            );
        let is_mark = self.code.is(self.statement, Operator::At);
        // `unittest.expectedFailure(test_a)` below a condition is about another test.
        let is_known = is_known && (is_mark || word != "expectedFailure");
        let is_skip = words::PYTHON_SKIPS.contains(&word) && self.is_after_dot(at) && is_known;
        if !is_skip {
            return self.call(at);
        }
        // `skip("why")` and `xfail(reason="why")` have no condition.
        let first = at + 2;
        let has_condition = end > first
            && self.code.kind(first) != TokenKind::Text
            && !self.code.is(first + 1, Operator::Equal);
        let is_plain = !word.starts_with("skipI") && !word.starts_with("skipU");
        let is_plain = is_plain && word != "skipif" && !has_condition;
        let text = word.to_owned();
        if is_mark {
            let reach = Reach::from(is_plain && self.depth == self.statement_depth);
            self.above.push((Skip { text, reach }, at));
        } else {
            let reach = Reach::from(is_plain && self.is_always_reached(self.statement_depth));
            self.skip(Skip { text, reach }, at);
        }
        at + 1
    }

    /// True when what stands at `depth` in the innermost block runs whenever the block does.
    fn is_always_reached(&self, depth: u32) -> bool {
        let own = &self.found[self.open.last().copied().unwrap_or(0)];
        own.depth == depth && !own.returns
    }

    fn go(&mut self, at: u32) -> u32 {
        if at == self.statement && self.is_go_check(at) {
            let end = self.statement_end(at + 1);
            self.check(self.joined(at, end), (at, end));
            return end;
        }
        // `var _ Handler = own` checks a type while the test is compiled.
        if self.code.keyword(at) == Some(Keyword::Var) && self.code.text(at + 1) == "_" {
            self.can_fail();
        }
        if self.code.keyword(at) == Some(Keyword::If) {
            self.condition(at);
            return at + 1;
        }
        let word = self.code.text(at);
        if self.is_after_dot(at) && self.code.is(at + 1, Operator::ParenOpen) {
            if self.is_go_fail(at) {
                self.can_fail();
                // In a `case` or an `else` the comparison is not known.
                if at > self.reported {
                    self.check("t.Fail".to_owned(), (at, at + 1));
                }
            } else if matches!(word, "Skip" | "Skipf" | "SkipNow") {
                let reach = Reach::from(self.is_always_reached(self.depth));
                let text = format!("{}.{word}", self.code.text(at.saturating_sub(2)));
                self.skip(Skip { text, reach }, at);
            }
        }
        self.call(at)
    }

    /// True for `t.Fatal(...)`. A logger has such methods too, and `err.Error()` is a text.
    fn is_go_fail(&self, at: u32) -> bool {
        let is_log = |own: &str| own.to_ascii_lowercase().contains("log");
        let word = self.code.text(at);
        words::GO_FAILS.contains(&word)
            && self.is_after_dot(at)
            && self.code.is(at + 1, Operator::ParenOpen)
            && !(word == "Error" && self.code.is(at + 2, Operator::ParenClose))
            && !is_log(self.code.text(at.saturating_sub(2)))
    }

    /// True for a statement of testify or Gomega: `s.Require().Equal(2, f(1))`.
    fn is_go_check(&self, at: u32) -> bool {
        let mut place = at;
        while self.code.kind(place) == TokenKind::Name {
            let word = self.code.text(place);
            let is_call = self.code.is(place + 1, Operator::ParenOpen);
            // `t.Error("x")` only reports. The `if` around it compares.
            let own = self.code.text(at);
            let reports = word == "Error"
                && (matches!(own, "t" | "b" | "f" | "tb")
                    || own.to_ascii_lowercase().contains("log"));
            // `buf.Len()` compares nothing.
            let has_argument = !self.code.is(place + 2, Operator::ParenClose);
            if is_call && has_argument && !reports && words::GO_METHODS.contains(&word) {
                return true;
            }
            let after = if is_call {
                self.code.close(place + 1) + 1
            } else {
                place + 1
            };
            if !self.code.is(after, Operator::Dot) {
                return false;
            }
            place = after + 1;
        }
        false
    }

    /// The form `if got != want { t.Errorf(...) }`.
    fn condition(&mut self, at: u32) {
        let mut open = at + 1;
        while !matches!(self.code.kind(open), TokenKind::End | TokenKind::LineEnd)
            && !self.code.is(open, Operator::BraceOpen)
        {
            open = self.code.close(open) + 1;
        }
        let end = self.code.close(open);
        let mut place = open + 1;
        while place < end {
            if self.is_go_fail(place) {
                self.reported = self.reported.max(end);
                let text = self.joined(at + 1, open);
                self.check(format!("if {text}"), (at, open));
                return;
            }
            place = self.code.close(place) + 1;
        }
    }

    fn script(&mut self, at: u32) -> u32 {
        let word = self.code.text(at);
        if self.code.kind(at) != TokenKind::Name {
            return at + 1;
        }
        if self.is_after_dot(at) {
            // `t.skip()` of node:test, `this.skip()` of Mocha.
            let holder = self.code.text(at.saturating_sub(2));
            let is_holder = matches!(holder, "t" | "this" | "ctx" | "context");
            if word == "skip" && self.code.is(at + 1, Operator::ParenOpen) && is_holder {
                let reach = Reach::from(self.is_always_reached(self.depth));
                let text = format!("{holder}.skip");
                self.skip(Skip { text, reach }, at);
            }
            return at + 1;
        }
        if words::SCRIPT_BLOCKS.contains(&word) {
            return self.script_block(at);
        }
        // `Expect<Equal<A, B>>` checks a type while the test is compiled.
        if matches!(word, "Expect" | "Assert") && self.code.is(at + 1, Operator::Less) {
            self.can_fail();
        }
        self.call(at)
    }

    /// A test or a group of tests: `it("adds", ...)`, `test.skip("adds", ...)`,
    /// `it.each(rows)("adds", ...)`.
    fn script_block(&mut self, at: u32) -> u32 {
        let mut call = self.code.text(at).to_owned();
        let mut is_always = call.starts_with('x');
        let mut is_only = call.starts_with('f');
        let mut is_skip = is_always || is_only;
        let mut is_group = call.ends_with("describe");
        let mut open = at + 1;
        while self.code.is(open, Operator::Dot) {
            let part = self.code.text(open + 1);
            if matches!(part, "step" | "extend" | "use" | "override") {
                return at + 1;
            }
            is_always |= matches!(part, "skip" | "todo" | "fixme");
            is_only |= part == "only";
            is_skip |= words::SCRIPT_SKIPS.contains(&part);
            is_group |= part == "describe";
            call.extend([".", part]);
            open += 2;
            // The title stands in the next call.
            if matches!(part, "each" | "for" | "skipIf" | "runIf") {
                let from = open;
                open = self.code.close(from) + 1;
                if part.ends_with("If") {
                    let condition = self.joined(from, open);
                    // Such a condition is none.
                    is_always |= matches!(
                        (part, &*condition),
                        ("skipIf", "(true)") | ("runIf", "(false)")
                    );
                    call.push_str(&condition);
                }
            }
        }
        let end = self.code.close(open);
        if !self.code.is(open, Operator::ParenOpen) || end == open {
            return at + 1;
        }
        let title = open + 1;
        if !matches!(
            self.code.kind(title),
            TokenKind::Text | TokenKind::TemplateStart
        ) {
            // `test.skip()` and `test.skip(isMobile, "why")` in the body of a Playwright test.
            if is_skip && !is_only {
                let is_plain = is_always && end == title;
                let reach = Reach::from(is_plain && self.is_always_reached(self.depth));
                call.push_str(&self.joined(open, end + 1));
                self.skip(Skip { text: call, reach }, at);
            }
            return at + 1;
        }
        let after = self.code.close(title) + 1;
        if after == end {
            // `it("adds")` waits for its code.
            (is_skip, is_always) = (true, true);
        }
        if let Some(options) = self.options(after) {
            is_only |= options.contains("only");
            (is_skip, is_always) = (true, !is_only);
            call.push_str(&options);
        }
        let name = self.joined(title, after);
        let name = name.trim_matches(['"', '\'', '`']).to_owned();
        let mut block = Block {
            name,
            role: if is_group { Role::Group } else { Role::Test },
            span: (at, end),
            // In the brackets of the call and of the function.
            depth: self.depth + 2,
            ..Block::default()
        };
        if is_skip {
            let reach = if is_only {
                Reach::Others
            } else {
                Reach::from(is_always)
            };
            block.skips.push((Skip { text: call, reach }, at));
        }
        self.start(block, after);
        at + 1
    }

    /// The options of `it("adds", { skip: true }, ...)`, when they skip something.
    fn options(&self, comma: u32) -> Option<String> {
        let open = comma + 1;
        if !self.code.is(comma, Operator::Comma) || !self.code.is(open, Operator::BraceOpen) {
            return None;
        }
        let end = self.code.close(open);
        let is_set = |place: u32| {
            matches!(self.code.text(place), "skip" | "todo" | "only")
                && self.code.is(place + 1, Operator::Colon)
                && self.code.text(place + 2) != "false"
        };
        (open..end).any(is_set).then(|| self.joined(open, end + 1))
    }

    /// The call at `at`, when its name says that it asserts.
    fn call(&mut self, at: u32) -> u32 {
        let word = self.code.text(at);
        let is_name = word.starts_with("assert")
            || word.starts_with("Assert")
            || match self.code.file.language {
                SourceLanguage::Go => word == "require",
                SourceLanguage::TypeScript
                | SourceLanguage::Script
                | SourceLanguage::JavaScript => word == "expect",
                SourceLanguage::Rust | SourceLanguage::Python => false,
            };
        let is_declared = at.checked_sub(1).is_some_and(|before| {
            matches!(
                self.code.keyword(before),
                Some(Keyword::Def | Keyword::Func | Keyword::Function)
            )
        });
        let goes_on = matches!(
            self.code.operator(at + 1),
            Some(Operator::ParenOpen | Operator::Dot | Operator::Less)
        );
        // `assert.New(t)` compares nothing.
        if !is_name || is_declared || !goes_on || self.code.text(at + 2) == "New" {
            return at + 1;
        }
        let end = if self.code.file.language == SourceLanguage::Python {
            self.chain_end(at)
        } else {
            self.statement_end(at + 1)
        };
        self.check(self.joined(at, end), (at, end));
        end
    }

    /// The end of `assert_that(x).is_equal_to(y)`. A `with` around it adds a colon or a name, and
    /// both are no part of the check.
    fn chain_end(&self, at: u32) -> u32 {
        let mut end = at + 1;
        loop {
            if self.code.is(end, Operator::ParenOpen) && self.code.close(end) > end {
                end = self.code.close(end) + 1;
            } else if self.code.is(end, Operator::Dot) {
                end += 2;
            } else {
                return end;
            }
        }
    }

    /// The place of the comma number `count` between `from` and `end`, outside of brackets.
    fn comma(&self, from: u32, end: u32, count: usize) -> u32 {
        let (mut angle, mut commas, mut at) = (0_u32, 0, from);
        while at < end {
            match self.code.operator(at) {
                // `HashMap::<_, _>`: a comma between types separates no arguments.
                Some(Operator::Less)
                    if angle > 0
                        || (at > from && self.code.is(at - 1, Operator::PathSeparator)) =>
                {
                    angle += 1;
                }
                Some(Operator::Greater) => angle = angle.saturating_sub(1),
                Some(Operator::Comma) if angle == 0 => commas += 1,
                _ => {}
            }
            if commas == count {
                return at;
            }
            at = self.code.close(at) + 1;
        }
        end
    }

    /// The end of the statement that `from` continues.
    fn statement_end(&self, from: u32) -> u32 {
        let is_script = !matches!(
            self.code.file.language,
            SourceLanguage::Python | SourceLanguage::Go | SourceLanguage::Rust
        );
        let mut at = from;
        loop {
            let operator = self.code.operator(at);
            let goes_on = matches!(operator, Some(Operator::Dot | Operator::OptionalDot));
            let is_end = match operator {
                Some(Operator::Semicolon) => true,
                Some(Operator::Comma) => self.code.file.language != SourceLanguage::Python,
                Some(Operator::BraceOpen) => self.code.file.language == SourceLanguage::Go,
                Some(other) => other.is_closing(),
                None => matches!(self.code.kind(at), TokenKind::LineEnd | TokenKind::End),
            };
            let is_new_line = is_script && !goes_on && self.code.file.tokens.is_after_break(at);
            if is_end || is_new_line {
                return at;
            }
            at = self.code.close(at) + 1;
        }
    }

    /// Looks at the calls of the blocks in which nothing can fail so far.
    fn calls(&mut self) {
        if self.detail == Detail::Bodies {
            self.uses();
        }
        self.hooks();
        let brought = self.brought();
        let product = self.product();
        let is_open =
            |(_, block): &(usize, &Block<'_>)| block.role == Role::Test && !block.can_fail;
        let tests: Vec<(u32, u32, usize)> = self
            .found
            .iter()
            .enumerate()
            .filter(is_open)
            .map(|(at, block)| (block.span.0, block.span.1, at))
            .collect();
        for call in &self.code.file.tree.calls {
            let Some(node) = self.code.file.tree.nodes.get(call.node.0 as usize) else {
                continue;
            };
            let next = tests.partition_point(|&(first, ..)| first <= node.token);
            let test = next.checked_sub(1).map(|at| tests[at]);
            let test = test.filter(|&(_, last, _)| node.token <= last);
            let helper = || self.of_function[call.function? as usize];
            let Some(own) = test.map(|(.., at)| at).or_else(helper) else {
                continue;
            };
            if self.found[own].can_fail {
                continue;
            }
            let names = call.callee.of(&self.code.file.tree.segments);
            let last = names.last().map_or("", |&name| self.code.text(name));
            if self.is_failing_call(call, names, last) {
                self.found[own].can_fail = true;
            } else if !last.is_empty() && (names.len() != 1 || !product.contains(last)) {
                let is_far = match names {
                    [_] => brought.contains(last) || brought.contains("*"),
                    [first, ..] => {
                        let root = self.code.text(*first);
                        brought.contains(root)
                            || matches!(root, "self" | "cls" | "this" | "super")
                            || self.code.is(first + 1, Operator::PathSeparator)
                    }
                    [] => false,
                };
                let name = last;
                self.found[own].calls.insert(Called { name, is_far });
            }
        }
    }

    /// Notes the names of all that each test calls.
    fn uses(&mut self) {
        self.checked.sort_unstable();
        let tests = self.found.iter().enumerate();
        let tests = tests.filter(|(_, block)| block.role == Role::Test);
        let tests: Vec<_> = tests.map(|(at, block)| (block.span, at)).collect();
        for call in &self.code.file.tree.calls {
            let names = call.callee.of(&self.code.file.tree.segments);
            let (Some(node), Some(&name)) = (
                self.code.file.tree.nodes.get(call.node.0 as usize),
                names.last(),
            ) else {
                continue;
            };
            let next = tests.partition_point(|&((first, _), _)| first <= node.token);
            let test = next.checked_sub(1).map(|at| tests[at]);
            let Some((_, own)) = test.filter(|&((_, last), _)| node.token <= last) else {
                continue;
            };
            let behind = self
                .checked
                .partition_point(|&(first, _)| first <= node.token);
            let is_checked = behind
                .checked_sub(1)
                .is_some_and(|at| node.token < self.checked[at].1);
            *self.found[own]
                .uses
                .entry(self.code.text(name))
                .or_default() |= !is_checked;
        }
    }

    /// A check in `afterEach` stands in the group and counts for each test of it.
    fn hooks(&mut self) {
        let mut end = 0;
        for block in self.found.iter_mut().skip(1) {
            if block.role == Role::Group && block.can_fail {
                end = end.max(block.span.1);
            }
            block.can_fail |= block.role == Role::Test && block.span.0 < end;
        }
    }

    /// The functions of the file that are no test code. A call of one of them is no helper, also when a
    /// helper elsewhere has the same name.
    fn product(&self) -> BTreeSet<&'a str> {
        let functions = self.code.file.tree.functions.iter();
        let is_product = |own: &&FunctionMark| {
            !self.is_test_file && !own.flags.has(FunctionFlags::TEST) && own.owner.is_none()
        };
        let own = functions.filter(is_product);
        own.map(|own| self.code.text(own.name)).collect()
    }

    /// The names that the imports of the file bring, with `*` when one brings all.
    fn brought(&self) -> BTreeSet<&'a str> {
        let tree = &self.code.file.tree;
        let names = tree.import_names.iter();
        let names = names.map(|own| own.here.unwrap_or(own.name));
        let modules = tree.imports.iter().filter_map(|own| {
            let path = own.path.of(&tree.segments);
            own.here.or_else(|| path.first().copied())
        });
        // The package of `import "own/helpers"` in Go has the last part as its name.
        let last = |own: &'a str| own.trim_matches('"').rsplit('/').next().unwrap_or(own);
        let tokens = names.chain(modules);
        let mut brought: BTreeSet<&str> = tokens.map(|own| last(self.code.text(own))).collect();
        if brought.contains(".") {
            brought.insert("*");
        }
        brought
    }

    /// True for a call that can end a test, as far as its names say. A doubt counts as yes.
    fn is_failing_call(&self, call: &CallMark, names: &[u32], last: &str) -> bool {
        let arguments = call.arguments.of(&self.code.file.tree.arguments);
        let gets = |words: &[&str]| {
            let mut all = arguments.iter().map(|own| own.value);
            // `done`, and `t.Errorf` as a value.
            all.any(|own| {
                let is_short = own.last == own.first
                    || (own.last == own.first + 2 && self.code.is(own.first + 1, Operator::Dot));
                is_short && words.contains(&self.code.text(own.first))
            })
        };
        let is_macro = names.last().is_some_and(|&name| {
            self.code.file.language == SourceLanguage::Rust && self.code.is(name + 1, Operator::Not)
        });
        if is_macro {
            return !words::QUIET_MACROS.contains(&last);
        }
        if words::may_fail(last) {
            return true;
        }
        let root = names.first().map_or("", |&name| self.code.text(name));
        match self.code.file.language {
            SourceLanguage::Rust => words::RUST_FAILS.contains(&last),
            // A function that gets the `t` of the test can end it.
            SourceLanguage::Go => {
                // `t.Run(name, own.test)` has its checks elsewhere.
                let is_named =
                    |own: &ArgumentMark| self.code.keyword(own.value.first) != Some(Keyword::Func);
                let runs_other = last == "Run" && arguments.get(1).is_some_and(is_named);
                runs_other || gets(&["t", "tb", "f"])
            }
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                // The test waits until somebody calls `done`.
                matches!(root, "t" | "cy")
                    || gets(&["done"])
                    || words::SCRIPT_FAILS.iter().any(|own| last.starts_with(own))
            }
            SourceLanguage::Python => false,
        }
    }
}
