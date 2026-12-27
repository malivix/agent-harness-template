//! Where a function ends in an error or handles one, as far as such code has a line of its own.
//!
//! | Language | Errors | Handlers |
//! | --- | --- | --- |
//! | Rust | `Err(...)` that makes a value, `bail!` | a match arm or `if let` with `Err(...)` |
//! | Python | `raise` | `except` |
//! | TypeScript | `throw` | `catch` |
//! | Go | below a decision, a `return` whose last value is an error | - |
//!
//! Some lines are those of the good way as well, so a report of lines cannot tell whether the error
//! was there: `?` and `ensure!` of Rust, `.catch()` of a promise, and in Go a `return` without
//! values or `return err` at the end. A call that gives its error on, as `return f(a)`, is not listed:
//! the error is made elsewhere.

use crate::engine::facts::{
    FileText, KeptFunction, Keyword, Node, NodeKind, Operator, SourceLanguage, TokenKind, Tokens,
};

/// One ending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ErrorEnd {
    pub(super) token: u32,
    /// Its line in the file.
    pub(super) line: u32,
    /// The line can run without this end.
    pub(super) is_shared: bool,
    /// It only hands on what can be an error. That it never ran is no news about an error.
    pub(super) is_passed: bool,
}

/// The first tokens of endings: those that make or handle an error, and those that hand one on.
#[derive(Debug, Default)]
struct Ends {
    own: Vec<u32>,
    passed: Vec<u32>,
}

/// How many tokens a look back takes at most. A longer line was not written by a person, and it could
/// have an error in each part.
const FAR: usize = 1000;

/// The code of one function or of a whole file.
#[derive(Clone, Copy, Debug)]
pub(super) struct Code<'a> {
    language: SourceLanguage,
    tokens: &'a Tokens,
    nodes: &'a [Node],
    text: &'a [u8],
    first_line: u32,
}

impl<'a> Code<'a> {
    pub(super) fn of(file: &FileText<'a>) -> Self {
        Self {
            language: file.language,
            tokens: file.tokens,
            nodes: &file.tree.nodes,
            text: file.text,
            first_line: 1,
        }
    }

    pub(super) fn of_function(own: &'a KeptFunction) -> Self {
        Self {
            language: own.language,
            tokens: &own.tokens,
            nodes: &own.nodes,
            text: &own.text,
            first_line: own.first_line,
        }
    }
}

/// The endings of `own`, which returns `result`.
pub(super) fn error_ends(own: Code<'_>, result: Option<&str>) -> Vec<ErrorEnd> {
    let found = Found { own };
    let tokens = match own.language {
        SourceLanguage::Rust => found.rust(),
        SourceLanguage::Go if gives_error(result.unwrap_or_default()) => found.go(),
        SourceLanguage::Go => Ends::default(),
        SourceLanguage::Python
        | SourceLanguage::TypeScript
        | SourceLanguage::Script
        | SourceLanguage::JavaScript => found.thrown(),
    };
    let made = tokens.own.into_iter().map(|token| ErrorEnd {
        token,
        line: found.line(token),
        is_shared: found.is_shared(token),
        is_passed: false,
    });
    let passed = tokens.passed.into_iter().map(|token| ErrorEnd {
        token,
        line: found.line(token),
        is_shared: true,
        is_passed: true,
    });
    made.chain(passed).collect()
}

/// True for `error` and for `(int, error)`.
fn gives_error(result: &str) -> bool {
    let mut words = result.split(|own: char| !own.is_alphanumeric() && own != '_' && own != '.');
    words.rfind(|word| !word.is_empty()) == Some("error")
}

struct Found<'a> {
    own: Code<'a>,
}

impl Found<'_> {
    fn is(&self, token: u32, operator: Operator) -> bool {
        self.has(token, TokenKind::Operator, operator.code())
    }

    fn is_word(&self, token: u32, word: Keyword) -> bool {
        self.has(token, TokenKind::Keyword, word.code())
    }

    fn has(&self, token: u32, kind: TokenKind, value: u32) -> bool {
        let (tokens, at) = (self.own.tokens, token as usize);
        tokens.kind.get(at) == Some(&kind) && tokens.value.get(at) == Some(&value)
    }

    fn text(&self, token: u32) -> &[u8] {
        self.own.tokens.text(token, self.own.text)
    }

    fn line(&self, token: u32) -> u32 {
        let start = self.own.tokens.start.get(token as usize).copied();
        let line = self.own.tokens.line_of(start.unwrap_or_default());
        self.own.first_line + line.saturating_sub(1)
    }

    /// The first token of the node at `at`.
    fn token(&self, at: usize) -> Option<u32> {
        self.own.nodes.get(at).map(|node| node.token)
    }

    /// True when the line can run without `token`: `if (a) throw b` and `case 1: raise A`.
    ///
    /// In Rust an error is a value and seldom stands first. There a decision, a block or a closure
    /// before it matters, but not what stands before the arrow of an arm, which has a count of its own.
    fn is_shared(&self, token: u32) -> bool {
        let line = self.line(token);
        let is_empty = |own: u32| {
            let kind = self.own.tokens.kind.get(own as usize);
            matches!(
                kind,
                Some(TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent)
            )
        };
        let before = (0..token).rev().filter(|&own| !is_empty(own));
        let mut before = before.take_while(|&own| self.line(own) == line);
        if self.own.language != SourceLanguage::Rust {
            return before.next().is_some();
        }
        let mate = |own: u32| self.own.tokens.mate.get(own as usize).copied();
        for own in before.by_ref().take(FAR) {
            if self.is(own, Operator::FatArrow) {
                return false;
            }
            let is_open = self.is(own, Operator::BraceOpen) && mate(own) > Some(token);
            let is_closure = self.is(own, Operator::BitOr) || self.is(own, Operator::Or);
            let is_choice = self.is_word(own, Keyword::If) || self.is_word(own, Keyword::Else);
            if is_open || is_closure || is_choice {
                return true;
            }
        }
        before.next().is_some()
    }

    /// `Err(` between two tokens.
    fn errors(&self, from: u32, to: u32) -> impl Iterator<Item = u32> + '_ {
        (from..to).filter(|&own| self.text(own) == b"Err" && self.is(own + 1, Operator::ParenOpen))
    }

    fn rust(&self) -> Ends {
        let mut ends = Vec::new();
        let mut passed = Vec::new();
        // The tokens before this one stand in a pattern that was looked at.
        let mut patterns: Vec<(u32, u32)> = Vec::new();
        for (at, node) in self.own.nodes.iter().enumerate() {
            match (node.kind, self.text(node.token)) {
                (NodeKind::Return, _) if node.has(Node::ON_ERROR) => {
                    passed.push(node.token);
                }
                (NodeKind::Call, b"ensure") => passed.push(node.token),
                (NodeKind::Call, b"bail") => ends.push(node.token),
                _ => {}
            }
            let is_choice = matches!(node.kind, NodeKind::Arm | NodeKind::If);
            let Some(pattern) = self.own.nodes.get(at + 1).filter(|_| is_choice) else {
                continue;
            };
            let block = self.token(at + 2 + pattern.size as usize);
            let (NodeKind::Condition, Some(block)) = (pattern.kind, block) else {
                continue;
            };
            if self.errors(pattern.token, block).next().is_some() {
                patterns.push((pattern.token, block));
                let is_brace = self.is(block, Operator::BraceOpen);
                ends.push(if is_brace { block + 1 } else { block });
            }
        }
        let count = u32::try_from(self.own.tokens.len()).unwrap_or(u32::MAX);
        let mut patterns = patterns.into_iter().peekable();
        for own in self.errors(0, count) {
            while patterns.next_if(|(_, end)| *end <= own).is_some() {}
            let is_pattern = patterns.peek().is_some_and(|(start, _)| *start <= own)
                || own > 0 && self.is_word(own - 1, Keyword::Let);
            if !is_pattern {
                ends.push(own);
            }
        }
        Ends { own: ends, passed }
    }

    fn thrown(&self) -> Ends {
        let mut ends = Ends::default();
        for (at, node) in self.own.nodes.iter().enumerate() {
            if node.kind == NodeKind::Throw {
                ends.own.push(node.token);
            } else if node.kind == NodeKind::Handler {
                ends.own.extend(self.body_of(at));
            } else if node.kind == NodeKind::Call && self.text(node.token) == b"catch" {
                ends.passed.push(node.token);
            }
        }
        ends
    }

    /// The first statement of a handler. `None` when it has none, as in `catch {}`.
    fn body_of(&self, at: usize) -> Option<u32> {
        let nodes = self.own.nodes;
        let first = nodes.get(at + 1)?;
        let block = if first.kind == NodeKind::Condition {
            at + 2 + first.size as usize
        } else {
            at + 1
        };
        let has_body = nodes.get(block)?.size > 0;
        self.token(block + 1).filter(|_| has_body)
    }

    fn go(&self) -> Ends {
        let mut ends = Ends::default();
        // Up to this node everything stands below a decision.
        let mut below = 0;
        for (at, node) in self.own.nodes.iter().enumerate() {
            if matches!(node.kind, NodeKind::If | NodeKind::Switch) {
                below = below.max(at + 1 + node.size as usize);
            }
            if node.kind == NodeKind::Return {
                match self.last_value(*node) {
                    LastValue::Error if at < below => ends.own.push(node.token),
                    LastValue::Error | LastValue::Absent => ends.passed.push(node.token),
                    LastValue::Other => {}
                }
            }
        }
        ends
    }

    /// The type of the last value is `error`, so each name but `nil` is one. A call can give both,
    /// unless its name has to do with errors.
    fn last_value(&self, node: Node) -> LastValue {
        let tokens = self.own.tokens;
        let mut token = node.token + 1;
        let (mut has_name, mut has_call, mut is_error) = (false, false, false);
        while let Some(kind) = tokens.kind.get(token as usize) {
            if matches!(kind, TokenKind::LineEnd | TokenKind::End)
                || self.is(token, Operator::Semicolon)
                || self.is(token, Operator::BraceClose)
            {
                break;
            }
            if self.is(token, Operator::Comma) {
                (has_name, has_call, is_error) = (false, false, false);
            } else if *kind == TokenKind::Name {
                let name = String::from_utf8_lossy(self.text(token)).to_ascii_lowercase();
                has_name |= name != "nil";
                is_error |= name.contains("err") || matches!(&*name, "new" | "wrap" | "wrapf");
            }
            has_call |= self.is(token, Operator::ParenOpen);
            // What stands in brackets says nothing about the value.
            token = match tokens.mate.get(token as usize) {
                Some(&mate) if mate > token && mate < u32::MAX => mate + 1,
                _ => token + 1,
            };
        }
        if token == node.token + 1 {
            LastValue::Absent
        } else if is_error || has_name && !has_call {
            LastValue::Error
        } else {
            LastValue::Other
        }
    }
}

/// What a `return` of Go gives back as its error.
enum LastValue {
    Error,
    /// `nil`, or a call that can give both.
    Other,
    /// The result has a name, and nobody sees its value here.
    Absent,
}
