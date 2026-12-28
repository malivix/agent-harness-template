//! The `View` type: the tokens of one file with the questions that all kinds of mutants ask.

use std::ops::Range;

use crate::engine::facts::{FunctionMark, Keyword, Operator, SourceLanguage, TokenKind, Tokens};

/// The longest expression that is written a second time.
const LONGEST: usize = 400;

/// The body of a function, in tokens. Both ends count.
#[derive(Clone, Copy, Debug)]
pub(super) struct Body {
    /// The first token of the function.
    pub(super) start: usize,
    /// Its name.
    pub(super) name: usize,
    /// The first token inside of the body.
    pub(super) first: usize,
    /// The last token of the function: `}` where the language has it.
    pub(super) last: usize,
    /// The type that it returns.
    pub(super) result: Option<(usize, usize)>,
}

/// One file.
#[derive(Clone, Copy, Debug)]
pub(super) struct View<'a> {
    pub(super) language: SourceLanguage,
    pub(super) text: &'a [u8],
    pub(super) tokens: &'a Tokens,
}

impl View<'_> {
    pub(super) fn kind(&self, at: usize) -> TokenKind {
        self.tokens.kind.get(at).copied().unwrap_or(TokenKind::End)
    }

    pub(super) fn operator(&self, at: usize) -> Option<Operator> {
        let code = *self.tokens.value.get(at)?;
        (self.kind(at) == TokenKind::Operator)
            .then(|| Operator::from_code(code))
            .flatten()
    }

    pub(super) fn is(&self, at: usize, operator: Operator) -> bool {
        self.operator(at) == Some(operator)
    }

    pub(super) fn is_word(&self, at: usize, word: Keyword) -> bool {
        self.kind(at) == TokenKind::Keyword && self.tokens.value.get(at) == Some(&word.code())
    }

    /// The text of a token.
    pub(super) fn words(&self, at: usize) -> &str {
        let at = u32::try_from(at).unwrap_or(u32::MAX);
        std::str::from_utf8(self.tokens.text(at, self.text)).unwrap_or_default()
    }

    pub(super) fn mate(&self, at: usize) -> Option<usize> {
        let mate = *self.tokens.mate.get(at)?;
        (mate != Tokens::NONE).then_some(mate as usize)
    }

    pub(super) fn line(&self, at: usize) -> u32 {
        self.tokens
            .line_of(self.tokens.start.get(at).copied().unwrap_or(0))
    }

    pub(super) fn bytes(&self, first: usize, last: usize) -> Range<usize> {
        let start = self.tokens.start.get(first).copied().unwrap_or(0) as usize;
        let end = self.tokens.end.get(last).copied().unwrap_or(0) as usize;
        start..end.max(start)
    }

    pub(super) fn is_python(&self) -> bool {
        self.language == SourceLanguage::Python
    }

    pub(super) fn is_rust(&self) -> bool {
        self.language == SourceLanguage::Rust
    }

    /// True for the tokens that stand for the end of a line or a block.
    pub(super) fn is_break(&self, at: usize) -> bool {
        matches!(
            self.kind(at),
            TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent | TokenKind::End
        )
    }

    /// The code from token `first` to `last` in one line, without comments. `None` when that is not
    /// possible or too long.
    pub(super) fn flat(&self, first: usize, last: usize) -> Option<String> {
        let mut out = String::new();
        for at in first..=last {
            if self.kind(at) == TokenKind::LineEnd {
                out.push(';');
                continue;
            }
            let own = self.bytes(at, at);
            let before = (at > first).then(|| self.bytes(at - 1, at - 1).end);
            if before.is_some_and(|end| end < own.start) {
                out.push(' ');
            }
            let words = self.words(at);
            if words.contains('\n') || out.len() + words.len() > LONGEST {
                return None;
            }
            out.push_str(words);
        }
        Some(out)
    }

    /// The body of a function, or `None` when it has none that can be changed.
    pub(super) fn body(&self, own: &FunctionMark) -> Option<Body> {
        let (start, name) = (own.span.first as usize, own.name as usize);
        let mut last = own.span.last as usize;
        while last > name && self.is_break(last) {
            last -= 1;
        }
        // The compiler runs such a one, and it has no variables of the system.
        let is_const = (start..name).any(|at| self.is_word(at, Keyword::Const));
        if is_const {
            return None;
        }
        let first = if self.is_python() {
            self.first_of_block(name, last)?
        } else {
            self.is(last, Operator::BraceClose)
                .then(|| self.mate(last))??
                + 1
        };
        let result = own.result;
        (first <= last).then_some(Body {
            start,
            name,
            first,
            last,
            result: result.map(|span| (span.first as usize, span.last as usize)),
        })
    }

    /// The first token of the block below the head of a function of Python. `None` when the body
    /// stands on the line of the head.
    fn first_of_block(&self, name: usize, last: usize) -> Option<usize> {
        let mut at = name + 1;
        while at < last && !self.is(at, Operator::Colon) {
            at = self.mate(at).filter(|mate| *mate > at).unwrap_or(at) + 1;
        }
        at += 1;
        if !self.is_break(at) {
            return None;
        }
        while at < last && self.is_break(at) {
            at += 1;
        }
        Some(at)
    }

    /// The brackets around `at`, from the inside out, up to the start of the body.
    pub(super) fn around(&self, at: usize, body: &Body) -> impl Iterator<Item = usize> + '_ {
        let first = body.first;
        let mut next = at;
        std::iter::from_fn(move || {
            while next > first {
                next -= 1;
                match self.mate(next) {
                    Some(mate) if mate < next => next = mate,
                    Some(_) => return Some(next),
                    None => {}
                }
            }
            None
        })
    }

    /// True for a token that is no code to try: in a macro, an attribute, a text with code inside,
    /// a constant, or in what is handed to a log, an assert, a
    /// sort or a hint about memory.
    pub(super) fn is_beside_code(&self, at: usize, body: &Body) -> bool {
        self.around(at, body).any(|open| {
            if self.kind(open) == TokenKind::TemplateStart {
                return true;
            }
            let before = open.checked_sub(1).filter(|before| *before >= body.first);
            let Some(before) = before else { return false };
            if self.is_rust() && (self.is(before, Operator::Not) || self.is(before, Operator::Hash))
            {
                // `!(a < b)` is code, and `name!(a < b)` is not.
                return self.is(before, Operator::Hash)
                    || before
                        .checked_sub(1)
                        .is_some_and(|name| self.kind(name) == TokenKind::Name);
            }
            self.is(open, Operator::ParenOpen) && self.is_quiet_call(before)
        }) || self.is_constant(at, body)
    }

    /// True when the call whose name ends at `name` changes nothing that a test should check.
    fn is_quiet_call(&self, name: usize) -> bool {
        if self.kind(name) != TokenKind::Name {
            return false;
        }
        let word = self.words(name).to_ascii_lowercase();
        let of = name
            .checked_sub(2)
            .filter(|_| self.is(name - 1, Operator::Dot));
        let of = of.map_or("", |of| self.words(of));
        let is_hint = ["reserve", "reserve_exact", "with_capacity", "grow"].contains(&&*word);
        is_hint || word.contains("sort") || of == "sort" || is_output(&word) || is_logger(of)
    }

    /// True inside of a `const` or `static` of Rust.
    fn is_constant(&self, at: usize, body: &Body) -> bool {
        if !self.is_rust() {
            return false;
        }
        let start = self.statement_start(at, body);
        self.is_word(start, Keyword::Const) || self.is_word(start, Keyword::Static)
    }

    /// The first token of the statement around `at`.
    fn statement_start(&self, at: usize, body: &Body) -> usize {
        let mut start = at;
        while start > body.first {
            let before = start - 1;
            if self.is(before, Operator::Semicolon)
                || self.is(before, Operator::BraceOpen)
                || self.is(before, Operator::BraceClose)
            {
                break;
            }
            start = self
                .mate(before)
                .filter(|mate| *mate < before)
                .unwrap_or(before);
        }
        start
    }
}

/// Names of functions that tell people something. What they get changes nothing that a test checks.
pub(super) fn is_output(name: &str) -> bool {
    const NAMES: [&str; 14] = [
        "log",
        "debug",
        "info",
        "warn",
        "warning",
        "error",
        "trace",
        "print",
        "println",
        "printf",
        "eprintln",
        "fprintf",
        "fprintln",
        "exception",
    ];
    let name = name.trim_start_matches('_');
    NAMES.contains(&name)
        || ["assert", "log_", "print_", "debug_"]
            .iter()
            .any(|start| name.starts_with(start))
}

/// Names of things whose methods only tell people something.
pub(super) fn is_logger(name: &str) -> bool {
    const NAMES: [&str; 8] = [
        "log", "logger", "logging", "slog", "tracing", "console", "fmt", "warnings",
    ];
    NAMES.contains(&name.trim_start_matches('_').to_ascii_lowercase().as_str())
}
