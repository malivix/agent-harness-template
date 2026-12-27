//! What each row says about one place that takes an error.

use std::collections::HashSet;
use std::ops::Range;

use super::super::marks::Mark;
use super::super::marks::code::Code;
use super::super::marks::remark::{Remark, is_explained};
use super::super::word_list::words_of;
use super::caught::Caught;
use super::{BROAD, LOST, SWALLOWED};
use crate::engine::facts::{Keyword, Operator, SourceLanguage, TokenKind, TokenSpan};

/// How the words of a name start that tell somebody of the error.
#[rustfmt::skip]
const TELLS: &[&str] = &[
    "log", "warn", "print", "trace", "exception", "report", "capture", "console", "error", "fail",
    "exit", "abort", "panic", "fatal", "debug", "notify", "toast", "alert", "reject",
    "throw", "stderr",
];

/// Calls whose error says no more than that they failed.
#[rustfmt::skip]
const MUTE: &[&str] = &[
    "try_from", "try_into", "TryFrom", "TryInto", "parse", "timeout", "timeout_at", "recv", "send",
    "try_reserve", "acquire", "acquire_owned", "try_acquire_owned", "acquire_many_owned", "set",
    "lock", "try_lock", "try_map", "strip_prefix", "into_string", "try_with", "catch_unwind", "set_port", "index_of", "from_bytes",
];

/// Kinds of Python errors whose name says all.
#[rustfmt::skip]
const PLAIN: &[&str] = &[
    "KeyError", "IndexError", "LookupError", "ValueError", "AttributeError", "StopIteration", "TimeoutError",
    "TimeoutExpired", "FileNotFoundError",
];

/// Calls that clean up. Nobody can do more when one of them fails.
#[rustfmt::skip]
const CLEANUP: &[&str] = &[
    "cancel", "close", "abort", "destroy", "kill", "unlink", "rm", "return", "dispose", "stop",
];

/// Rules of linters that forbid a wide handler. A comment that names one is a decision.
const WAIVED: &[&str] = &["BLE001", "E722", "broad-except", "broad-exception-caught"];

/// Calls whose failure is no news: a receiver that is gone, and an error that was looked at.
const UNHEARD: &[&str] = &["send", "inspect_err"];

/// Macros whose failure is no news: a message that nobody can read. `fs::write` is none of them.
const MESSAGES: &[&str] = &["write", "writeln"];

/// The most tokens of a chain that are read.
const FAR: u32 = 400;

/// The most steps back through a chain of calls.
const STEPS: usize = 64;

/// What the body of a handler does.
#[derive(Clone, Copy, PartialEq)]
enum Does {
    Nothing,
    /// It only gives a fixed value back or goes on.
    Default,
    More,
}

pub(super) fn judge(code: &Code<'_>, own: &Caught<'_>, remarks: &[Remark<'_>]) -> Option<Mark> {
    let body = || own.body.clone();
    let carriers = carriers(code, own);
    let holds = |mut part: Range<u32>| part.any(|at| carriers.contains(code.text(at)));
    let raises =
        body().any(|at| code.is_word(at, Keyword::Raise) || code.is_word(at, Keyword::Throw));
    let does = does(code, own);
    // The reason can stand above the handler too.
    let (first, last) = (code.line(own.first), code.line(own.body.end));
    let has_reason = || is_explained(remarks, first, last);
    if does != Does::More && has_reason() {
        return None;
    }
    let mark = |kind, what: &str| {
        let quote = code.quote(own.first, own.body.end + u32::from(own.body.is_empty()));
        Some(Mark::new(
            kind,
            code.line(own.first),
            &format!("{what}: `{quote}`"),
        ))
    };
    let head = own.first..own.body.start;
    let plain = head.filter(|&at| PLAIN.contains(&code.text(at))).count();
    let is_plain = !own.is_root && plain > 0;
    // Of two kinds nobody learns which one it was.
    let says_all = is_plain && plain == 1;
    if does == Does::Nothing && (is_plain || is_cleanup(code, own.first)) {
        return None;
    }
    if does == Does::Nothing {
        return mark(SWALLOWED, "an error that nobody sees");
    }
    // The end of the last block whose condition asks the error what it is. An error that is new there
    // says the same as the old one.
    let mut asked = 0;
    let mut errors = body().filter_map(|at| {
        if let Some((_, block)) = condition(code, at).filter(|(asks, _)| holds(asks.clone())) {
            asked = asked.max(code.mate(block).unwrap_or(block));
        }
        new_error(code, own, at).filter(|_| at > asked)
    });
    if let Some(error) = errors.find(|error| !says_all && !holds(error.clone())) {
        let quote = code.quote(error.start, error.end);
        let text = format!("a new error without its cause: `{quote}`");
        return Some(Mark::new(LOST, code.line(error.start), &text));
    }
    if raises || holds(body()) {
        return None;
    }
    let is_go = code.file.language == SourceLanguage::Go;
    // A `false` tells the caller that it failed.
    let is_told = || body().any(|at| code.text(at) == "false") || gives_named(code, own);
    if is_go && does == Does::Default && own.is_own && !is_told() {
        return mark(SWALLOWED, "an error becomes a normal result");
    }
    let tells = || {
        let mut names = body().filter(|&at| code.is_name(at));
        names.any(|at| {
            words_of(code.text(at)).any(|word| TELLS.iter().any(|tell| word.starts_with(tell)))
        })
    };
    let is_decided = || is_waived(code, own, remarks) || has_reason();
    if own.is_root && !tells() && !is_decided() {
        return mark(BROAD, "takes every error and tells nobody");
    }
    None
}

/// True for a bare `return` in a function of Go that has the error as a named result.
fn gives_named(code: &Code<'_>, own: &Caught<'_>) -> bool {
    let mut words = own.body.clone();
    let mut words = words
        .by_ref()
        .filter(|&at| code.kind(at) != TokenKind::LineEnd);
    let is_bare = words
        .next()
        .is_some_and(|at| code.is_word(at, Keyword::Return));
    if !is_bare || words.next().is_some() {
        return false;
    }
    let functions = code.file.tree.functions.iter();
    let around =
        functions.filter(|mark| mark.span.first <= own.first && own.first <= mark.span.last);
    // The innermost one starts last.
    let result = around
        .max_by_key(|mark| mark.span.first)
        .and_then(|mark| mark.result);
    result.is_some_and(|TokenSpan { first, last }| {
        (first..=last).any(|at| own.names.contains(&code.text(at)))
    })
}

/// True for `.cancel().catch(`.
fn is_cleanup(code: &Code<'_>, first: u32) -> bool {
    let open = code.mate(first.wrapping_sub(2));
    open.is_some_and(|open| CLEANUP.contains(&code.text(open.wrapping_sub(1))))
}

fn is_waived(code: &Code<'_>, own: &Caught<'_>, remarks: &[Remark<'_>]) -> bool {
    let line = code.line(own.first);
    let next = remarks.partition_point(|remark| remark.line < line);
    let here = remarks[next..]
        .iter()
        .take_while(|remark| remark.line == line);
    here.into_iter()
        .any(|remark| WAIVED.iter().any(|rule| remark.text.contains(rule)))
}

/// The names of the error and those that get their value from it: `const text = error.message`.
fn carriers<'a>(code: &Code<'a>, own: &Caught<'a>) -> HashSet<&'a str> {
    let mut names: HashSet<&str> = own.names.iter().copied().collect();
    let mut start = own.body.start;
    let mut written = None;
    for at in own.body.clone() {
        if code.kind(at) == TokenKind::LineEnd || code.is(at, Operator::Semicolon) {
            written = None;
            start = at + 1;
        } else if code.is_word(at, Keyword::Const) || code.is_word(at, Keyword::Let) {
            start = at + 1;
        } else if code.is(at, Operator::Equal) || code.is(at, Operator::Define) {
            written = Some(start..at);
            start = at + 1;
        } else if names.contains(code.text(at))
            && let Some(written) = written.take()
        {
            let new = written.filter(|&token| code.is_name(token));
            names.extend(new.map(|token| code.text(token)));
        }
    }
    names
}

fn does(code: &Code<'_>, own: &Caught<'_>) -> Does {
    let is_layout = |at: &u32| {
        matches!(
            code.kind(*at),
            TokenKind::LineEnd | TokenKind::Indent | TokenKind::Dedent
        ) || code.is(*at, Operator::Semicolon)
            || code.is_word(*at, Keyword::Pass)
            || code.is(*at, Operator::Ellipsis)
    };
    let mut rest = own.body.clone().filter(|at| !is_layout(at));
    let Some(first) = rest.next() else {
        return Does::Nothing;
    };
    let is_fixed = |at: u32| {
        code.kind(at) != TokenKind::Name && code.kind(at) != TokenKind::TemplateStart
            || matches!(code.text(at), "nil" | "undefined" | "true" | "false")
    };
    let is_jump = code.is_word(first, Keyword::Continue) || code.is_word(first, Keyword::Break);
    let is_return = code.is_word(first, Keyword::Return);
    let is_unit = code.is(first, Operator::ParenOpen) && code.mate(first) == Some(first + 1);
    let mut count = 0;
    let is_simple = rest.all(|at| {
        count += 1;
        is_fixed(at)
    });
    if is_unit && is_simple && count == 1 {
        Does::Nothing
    } else if is_simple && count <= 6 && (is_return || is_jump) {
        Does::Default
    } else {
        Does::More
    }
}

/// The tokens that the `if` or `switch` at `at` asks, and the start of its block or statement.
fn condition(code: &Code<'_>, at: u32) -> Option<(Range<u32>, u32)> {
    if !code.is_word(at, Keyword::If) && !code.is_word(at, Keyword::Switch) {
        return None;
    }
    let block = if code.file.language == SourceLanguage::Go {
        let ends = |&token: &u32| {
            code.is(token, Operator::BraceOpen) || code.kind(token) == TokenKind::LineEnd
        };
        (at..code.len()).find(ends)?
    } else {
        code.mate(at + 1)? + 1
    };
    Some((at..block, block))
}

/// The tokens of a new error that starts at `at`.
fn new_error(code: &Code<'_>, own: &Caught<'_>, at: u32) -> Option<Range<u32>> {
    let is_new = match code.file.language {
        SourceLanguage::Go => {
            matches!(
                (code.text(at), code.text(at + 2)),
                ("errors", "New" | "Errorf") | ("fmt", "Errorf")
            ) && code.is(at + 1, Operator::Dot)
        }
        SourceLanguage::Rust => false,
        // Python keeps the error that was caught beside the new one, unless the code forbids it.
        SourceLanguage::Python => {
            if !code.is_word(at, Keyword::From) || !code.is_word(at + 1, Keyword::PyNone) {
                return None;
            }
            let mut before = (own.body.start..at).rev();
            let raise = before.find(|&token| code.is_word(token, Keyword::Raise))?;
            return Some(raise..at + 2);
        }
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            code.is_word(at, Keyword::Throw) && code.is_word(at + 1, Keyword::New)
        }
    };
    let mut open = (at..own.body.end).filter(|&token| code.is(token, Operator::ParenOpen));
    let end = is_new.then(|| open.next().and_then(|open| code.mate(open)))?;
    Some(at..end.unwrap_or(at + 1) + 1)
}

/// `.map_err(|_| ...)` and `.ok();`. `let _ = f();` is no row: it mostly drops an answer that a
/// receiver no longer waits for, or silences an unused name.
pub(super) fn dropped(code: &Code<'_>, remarks: &[Remark<'_>], marks: &mut Vec<Mark>) {
    for token in 1..code.len() {
        let word = code.text(token);
        if !matches!(word, "map_err" | "ok") || !code.is(token - 1, Operator::Dot) {
            continue;
        }
        let first = chain(code, token);
        // A long block in the chain is read in part, which keeps the time linear.
        let near = first.max(token.saturating_sub(FAR))..token;
        let is_lost = || {
            let mut names = near.clone();
            word == "map_err"
                && code.is(token + 2, Operator::BitOr)
                && code.text(token + 3).starts_with('_')
                && !names.any(|at| MUTE.contains(&code.text(at)))
                // This error has no place for a cause.
                && code.quote(token + 5, token + 8) != "fmt::Error"
        };
        let is_unheard = |at: u32| {
            let own = code.text(at);
            let is_macro = || code.is(at + 1, Operator::Not);
            UNHEARD.contains(&own) || (MESSAGES.contains(&own) && is_macro())
        };
        let is_dropped = || {
            let before = code.text(first.wrapping_sub(1));
            word == "ok"
                && code.is(token + 3, Operator::Semicolon)
                && matches!(before, ";" | "{" | "}" | "")
                && !near.clone().any(is_unheard)
        };
        let (kind, what) = if is_lost() {
            (LOST, "a new error without its cause")
        } else if is_dropped() {
            (SWALLOWED, "an error that nobody sees")
        } else {
            continue;
        };
        let line = code.line(token);
        if !code.is_test(token) && !is_explained(remarks, line, line) {
            // The name of the call that failed tells more than what follows.
            let quote = code.quote(first, token + 1);
            marks.push(Mark::new(kind, line, &format!("{what}: `{quote}`")));
        }
    }
}

/// The first token of the calls that end at `token`, not further back than a few of them.
fn chain(code: &Code<'_>, token: u32) -> u32 {
    let mut first = token;
    for _ in 0..STEPS {
        let before = first.wrapping_sub(1);
        // A block that ends the line above is a statement of its own.
        let is_new = code.file.tokens.is_after_break(first)
            && code.kind(first) != TokenKind::Operator
            && code.is(before, Operator::BraceClose);
        if is_new {
            break;
        }
        if let Some(open) = code.mate(before).filter(|&open| open < before) {
            first = open;
        } else if matches!(
            code.text(before),
            "" | ";" | "{" | "}" | "=" | "return" | "=>" | "(" | "," | "|" | "&&" | "||" | "["
        ) {
            break;
        } else {
            first = before;
        }
    }
    first
}
