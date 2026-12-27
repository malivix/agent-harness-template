//! The row `commented-code-and-stubs`: code that is missing, and code that nobody runs.

use std::collections::BTreeSet;

use super::super::word_list::words_of;
use super::code::Code;
use super::remark::Remark;
use super::{Mark, STUB};
use crate::engine::facts::{ItemKind, Keyword, Operator, SourceLanguage, TokenKind};

/// What a text says that stands in the place of code.
const MISSING: &[&str] = &[
    "not implemented",
    "not yet implemented",
    "unimplemented",
    "implement me",
];

/// Words that mark open work.
const OPEN: &[&str] = &["TODO", "FIXME", "XXX", "HACK"];

/// What a mark of open work says behind its word.
const WITHOUT: &str = " without an issue";

/// Names of standards that look like a ticket: `UTF-8`.
const STANDARDS: &[&str] = &["UTF", "SHA", "ISO", "RFC", "ES"];

/// What can follow the words at the end of a text.
const AFTER: &[&str] = &[" yet", " so far", " here"];

/// How many functions back the one around a statement is looked for.
const NEAR: usize = 16;

/// The fewest lines of commented code.
const LINES: usize = 2;

pub(super) fn find(code: &Code<'_>, remarks: &[Remark<'_>], marks: &mut Vec<Mark>) {
    for token in 0..code.len() {
        if is_stub(code, token) && !code.is_test(token) {
            let end = (token..code.len()).find(|&at| {
                matches!(code.kind(at), TokenKind::LineEnd | TokenKind::End)
                    || code.is(at, Operator::Semicolon)
                    || at > token && code.file.tokens.is_after_break(at)
            });
            let quote = code.quote(token, end.unwrap_or(token + 1));
            marks.push(Mark::new(
                STUB,
                code.line(token),
                &format!("not written yet: `{quote}`"),
            ));
        }
    }
    for remark in remarks {
        if let Some(word) = open_work(remark.text) {
            let text = format!("{word}{WITHOUT}: `{}`", short(remark.text));
            marks.push(Mark::new(STUB, remark.line, &text));
        }
    }
    let is_run = |a: &Remark<'_>, b: &Remark<'_>| {
        let is_plain = |own: &Remark<'_>| own.is_alone && !own.is_doc;
        is_plain(a) && is_plain(b) && b.line == a.line + 1
    };
    let is_code = |text| is_code(text, code.file.language);
    for run in remarks.chunk_by(is_run) {
        if is_go_doc(code, run) && !is_code(run[0].text) {
            continue;
        }
        let mut code_lines = run.iter().filter(|own| is_code(own.text));
        let first = code_lines.next();
        let count = code_lines.count() + 1;
        if let Some(first) = first.filter(|_| count >= LINES && count * 2 > run.len()) {
            let text = format!("code in a comment: `{}`", short(first.text));
            marks.push(Mark::new(STUB, first.line, &text));
        }
    }
}

/// True for the comment above an item of Go, which can show how to use it.
fn is_go_doc(code: &Code<'_>, run: &[Remark<'_>]) -> bool {
    let next = run.last().map_or(0, |last| last.line + 1);
    let token = code.first_of(next);
    let words = ["func", "type", "var", "const", "package"];
    code.file.language == SourceLanguage::Go
        && code.line(token) == next
        && words.contains(&code.text(token))
}

fn short(text: &str) -> String {
    text.chars().take(60).collect()
}

fn says_missing(code: &Code<'_>, token: u32) -> bool {
    let text = code.text(token).trim_matches(['"', '\'', '`']);
    let small = text.to_lowercase();
    // An app can have a todo list.
    let is_todo = has_word(text, "TODO") || small == "todo" || small.starts_with("todo:");
    // `export is not implemented yet`, but not `not implemented for bytes`: that is an answer.
    let end = small.trim_end_matches(['.', '!']);
    let end = AFTER.iter().find_map(|word| end.strip_suffix(word));
    let end = end.unwrap_or(small.trim_end_matches(['.', '!']));
    let is_missing = |words: &&str| small.starts_with(words) || end.ends_with(words);
    let is_missing = is_todo || MISSING.iter().any(is_missing);
    code.kind(token) == TokenKind::Text && is_missing
}

/// True for the first token of a statement that only says that something is missing.
fn is_stub(code: &Code<'_>, token: u32) -> bool {
    match code.file.language {
        SourceLanguage::Rust => {
            code.is(token + 1, Operator::Not)
                && match code.text(token) {
                    "todo" | "unimplemented" => code.is(token + 2, Operator::ParenOpen),
                    "panic" => says_missing(code, token + 3),
                    _ => false,
                }
        }
        SourceLanguage::Python => {
            code.is_word(token, Keyword::Raise)
                && code.text(token + 1) == "NotImplementedError"
                && is_bare(code, token + 2)
                && !is_abstract(code, token)
        }
        SourceLanguage::Go => code.text(token) == "panic" && says_missing(code, token + 2),
        SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
            code.is_word(token, Keyword::Throw)
                && code.is_word(token + 1, Keyword::New)
                && says_missing(code, token + 4)
        }
    }
}

/// True unless a message says for which input the code is missing: such an error is a finished
/// answer.
fn is_bare(code: &Code<'_>, open: u32) -> bool {
    !code.is(open, Operator::ParenOpen)
        || code.is(open + 1, Operator::ParenClose)
        || says_missing(code, open + 1)
}

/// A method of a class says so for the classes below it.
fn is_abstract(code: &Code<'_>, token: u32) -> bool {
    let tree = code.file.tree;
    let next = tree
        .functions
        .partition_point(|own| own.span.first <= token);
    // Functions that end before it can stand between, but a few steps back are enough.
    let near = tree.functions[..next].iter().rev().take(NEAR);
    let around = near.into_iter().find(|own| token <= own.span.last);
    let owner = around.and_then(|own| own.owner);
    let owner = owner.and_then(|owner| tree.items.get(owner as usize));
    owner.is_some_and(|owner| owner.kind == ItemKind::Type)
}

/// True when the marks `old` and `now` share at least half of the words of the shorter one. One without
/// words can have meant anything.
pub(super) fn is_reworded(old: &str, now: &str) -> bool {
    let words = |text: &str| -> BTreeSet<String> {
        let own = text.split_once(WITHOUT).map_or(text, |(_, rest)| rest);
        // The first one is the mark.
        words_of(own).skip(1).collect()
    };
    let (old, now) = (words(old), words(now));
    old.intersection(&now).count() * 2 >= old.len().min(now.len())
}

/// The first words of a mark of open work. The words behind them can change without new work.
pub(super) fn open_kind(text: &str) -> Option<&'static str> {
    let word = OPEN.iter().find(|word| has_word(text, word))?;
    text[word.len()..].starts_with(WITHOUT).then_some(word)
}

/// The word of open work without an issue, a link or a ticket.
fn open_work(text: &str) -> Option<&'static str> {
    let word = OPEN.iter().find(|word| has_word(text, word))?;
    let mut parts = text.split('#').skip(1);
    let has_issue = parts.any(|rest| rest.starts_with(|sign: char| sign.is_ascii_digit()));
    let mut words = text.split(|sign: char| !sign.is_ascii_alphanumeric() && sign != '-');
    (!has_issue && !words.any(is_ticket) && !text.contains("://")).then_some(word)
}

/// True for a text that starts with `word` and not with a longer one.
fn has_word(text: &str, word: &str) -> bool {
    let rest = text.strip_prefix(word);
    rest.is_some_and(|rest| !rest.starts_with(|sign: char| sign.is_alphanumeric()))
}

/// `ABC-12`, but not `n-1` or `2024-05`.
fn is_ticket(word: &str) -> bool {
    word.split_once('-').is_some_and(|(key, number)| {
        let mut signs = key.chars();
        key.len() > 1
            && key.starts_with(|sign: char| sign.is_ascii_uppercase())
            && signs.all(|sign| sign.is_ascii_uppercase() || sign.is_ascii_digit())
            && !STANDARDS.contains(&key)
            && number.starts_with(|sign: char| sign.is_ascii_digit())
    })
}

/// A guess from the shape of one line.
fn is_code(text: &str, language: SourceLanguage) -> bool {
    let is_name = |sign: char| sign.is_alphanumeric() || "_.[]\"'*&".contains(sign);
    let starts = |words: &[&str]| words.iter().any(|word| text.starts_with(word));
    let is_assigned = || {
        let sides = text.split_once(" = ").or_else(|| text.split_once(" := "));
        sides.is_some_and(|(left, _)| {
            let left = left.trim_start_matches("let ").trim_start_matches("const ");
            let left = left.trim_start_matches("var ").trim_start_matches("mut ");
            !left.is_empty() && left.chars().all(|sign| is_name(sign) || sign == ',')
        })
    };
    let is_call = || {
        let name = text.split('(').next().unwrap_or_default();
        text.ends_with(')')
            && !name.is_empty()
            && name.len() < text.len()
            && name.chars().all(is_name)
    };
    if language == SourceLanguage::Python {
        let is_head = text.ends_with(':')
            && starts(&[
                "if ", "for ", "def ", "while ", "class ", "with ", "elif ", "else:", "try:",
                "except",
            ]);
        return is_head || is_assigned() || is_call() || starts(&["import ", "return ", "raise "]);
    }
    text.ends_with([';', '{']) || matches!(text, "}" | "})" | "},") || is_assigned() || is_call()
}
