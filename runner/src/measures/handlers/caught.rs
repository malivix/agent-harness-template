//! The `Caught` type.

use std::ops::Range;

use super::super::marks::code::Code;
use crate::engine::Fuel;
use crate::engine::answer::Reason;
use crate::engine::facts::{Keyword, Operator, SourceLanguage, TokenKind};

/// How many steps before `if err != nil` the error gets its value. A part in brackets is one step.
const NEAR: u32 = 48;

/// A place that takes an error: `except`, `catch`, `if err != nil` or `Err(..) =>`.
pub(super) struct Caught<'a> {
    /// Its first token.
    pub(super) first: u32,
    /// The tokens of its body, without the brackets.
    pub(super) body: Range<u32>,
    /// The names of the error, or of the parts of it that a pattern takes. Empty without one.
    pub(super) names: Vec<&'a str>,
    /// It takes every error, also those that nobody thought of.
    pub(super) is_root: bool,
    /// The error has its value from the lines before, so no other place holds it.
    pub(super) is_own: bool,
}

impl<'a> Caught<'a> {
    /// All of a file, in its order. Fails where so many stand inside of each other that reading each
    /// one takes more than linear time.
    pub(super) fn all(code: &Code<'a>) -> Result<Vec<Self>, Reason> {
        let read = match code.file.language {
            SourceLanguage::Python => python,
            SourceLanguage::Go => go,
            SourceLanguage::Rust => rust,
            SourceLanguage::TypeScript | SourceLanguage::Script | SourceLanguage::JavaScript => {
                script
            }
        };
        let mut fuel = Fuel::for_tree(code.len() as usize);
        let found = (0..code.len()).filter_map(|token| read(code, token));
        let drawn = found.map(|own| {
            fuel.draw(u64::from(own.body.end - own.first))?;
            Ok(own)
        });
        drawn.collect()
    }
}

/// What stands between a bracket and its partner.
fn inside(code: &Code<'_>, open: u32) -> Option<Range<u32>> {
    let end = code.mate(open)?;
    (end > open).then_some(open + 1..end)
}

fn python<'a>(code: &Code<'a>, first: u32) -> Option<Caught<'a>> {
    if !code.is_word(first, Keyword::Except) {
        return None;
    }
    let mut colon = first + 1;
    while !code.is(colon, Operator::Colon) {
        if matches!(code.kind(colon), TokenKind::LineEnd | TokenKind::End) {
            return None;
        }
        colon = code.close(colon) + 1;
    }
    let is_root = colon == first + 1
        || (first..colon).any(|at| matches!(code.text(at), "Exception" | "BaseException"));
    // Python 2 wrote `except Error, name:`.
    let sign = colon.wrapping_sub(2);
    let has_name = code.is_word(sign, Keyword::As) || code.is(sign, Operator::Comma);
    let mut depth = 0_u32;
    let is_block = code.kind(colon + 1) == TokenKind::LineEnd;
    let end = (colon + 1..code.len()).find(|&at| {
        let kind = code.kind(at);
        if kind == TokenKind::Indent {
            depth += 1;
        } else if kind == TokenKind::Dedent {
            depth = depth.saturating_sub(1);
            return depth == 0;
        }
        kind == TokenKind::End || kind == TokenKind::LineEnd && !is_block
    })?;
    Some(Caught {
        first,
        body: colon + 1..end,
        names: has_name.then(|| code.text(colon - 1)).into_iter().collect(),
        is_root,
        is_own: true,
    })
}

/// `catch (e) {`, `catch {` and `.catch((e) => {`.
fn script<'a>(code: &Code<'a>, first: u32) -> Option<Caught<'a>> {
    if code.text(first) != "catch" {
        return None;
    }
    let is_promise = matches!(code.text(first.wrapping_sub(1)), "." | "?.");
    let mut at = first + 1;
    let mut names = Vec::new();
    if is_promise {
        at += 1;
        if code.is_name(at) && code.is(at + 1, Operator::FatArrow) {
            names.push(code.text(at));
            at += 1;
        }
    }
    if code.is(at, Operator::ParenOpen) {
        let close = code.mate(at)?;
        // Behind a name only its type follows.
        let is_pattern = code.is(at + 1, Operator::BraceOpen);
        let last = if is_pattern { close } else { close.min(at + 2) };
        let own = (at + 1..last).filter(|&token| code.is_name(token));
        names.extend(own.map(|token| code.text(token)));
        at = close + 1;
    }
    let tried = code.mate(first.wrapping_sub(1));
    let tried = tried.filter(|open| code.is_word(open.wrapping_sub(1), Keyword::Try));
    if is_promise && code.is(at, Operator::FatArrow) {
        at += 1;
    } else if tried.is_none() {
        // A method can have the name too.
        return None;
    }
    if !code.is(at, Operator::BraceOpen) {
        return None;
    }
    // A language without kinds of errors in its `catch` leaves only a short `try` as a narrow one.
    let is_root = tried.is_some_and(|open| tries_much(code, open));
    Some(Caught {
        first,
        body: inside(code, at)?,
        names,
        is_root,
        is_own: true,
    })
}

/// True for a block with more than two statements. The file need not write semicolons.
fn tries_much(code: &Code<'_>, open: u32) -> bool {
    let end = code.mate(open).unwrap_or(open);
    let (mut at, mut count) = (open + 1, 0);
    while at < end && count <= 2 {
        let before = at - 1;
        let is_value = code.kind(before) != TokenKind::Operator || code.mate(before).is_some();
        let is_line =
            code.file.tokens.is_after_break(at) && is_value && code.kind(at) != TokenKind::Operator;
        if at == open + 1 || code.is(before, Operator::Semicolon) || is_line {
            count += 1;
        }
        at = code.close(at) + 1;
    }
    count > 2
}

/// `if err != nil {`, also behind a statement: `if err := f(); err != nil {`.
fn go<'a>(code: &Code<'a>, first: u32) -> Option<Caught<'a>> {
    let name = code.text(first);
    let is_error = code.is_name(first) && (name.starts_with("err") || name.ends_with("Err"));
    let before = first.wrapping_sub(1);
    let is_start = code.is_word(before, Keyword::If) || code.is(before, Operator::Semicolon);
    let is_whole = code.is(first + 1, Operator::Different)
        && code.text(first + 2) == "nil"
        && code.is(first + 3, Operator::BraceOpen);
    if !(is_error && is_start && is_whole) {
        return None;
    }
    // Else a result of the function or a variable around it can carry the error out.
    let mut at = first;
    let is_own = (0..NEAR).any(|_| {
        let last = at.saturating_sub(1);
        at = code.mate(last).filter(|&open| open < last).unwrap_or(last);
        code.text(at) == name && code.is(at + 1, Operator::Define)
    });
    Some(Caught {
        first,
        body: inside(code, first + 3)?,
        names: vec![name],
        is_root: false,
        is_own,
    })
}

/// `Err(_) => {}` and `Err(e) => ...,`. A pattern that names a kind of error is a decision.
fn rust<'a>(code: &Code<'a>, first: u32) -> Option<Caught<'a>> {
    if code.text(first) != "Err" || !code.is(first + 1, Operator::ParenOpen) {
        return None;
    }
    let close = first + 3;
    if code.mate(first + 1) != Some(close) || !code.is(close + 1, Operator::FatArrow) {
        return None;
    }
    let open = close + 2;
    let body = if code.is(open, Operator::BraceOpen) {
        inside(code, open)?
    } else {
        let mut at = open;
        let ends = |token| code.is(token, Operator::Comma) || code.is(token, Operator::BraceClose);
        while !ends(at) && code.kind(at) != TokenKind::End {
            at = code.close(at) + 1;
        }
        open..at
    };
    Some(Caught {
        first,
        body,
        names: Some(code.text(first + 2))
            .filter(|name| !name.starts_with('_'))
            .into_iter()
            .collect(),
        is_root: false,
        is_own: true,
    })
}
