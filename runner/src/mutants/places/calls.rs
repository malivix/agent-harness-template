//! A call that stands alone as a statement can be left out.

use super::view::{Body, View, is_logger, is_output};
use crate::engine::facts::{Keyword, Operator, TokenKind};
use crate::mutants::place::{Edit, Shape};
use crate::mutants::{MutantKind, Place};

/// Calls that no test can miss: they only save time or free something.
const IDLE: [&str; 13] = [
    "reserve",
    "reserve_exact",
    "shrink_to_fit",
    "grow",
    "close",
    "flush",
    "drop",
    "sleep",
    "yield_now",
    "spin_loop",
    "collect_garbage",
    "gc",
    "clip",
];

/// The place for the statement that starts at token `at`, when it is one call and nothing else.
pub(super) fn left_out(view: &View<'_>, at: usize, body: &Body) -> Option<Place> {
    if !starts_statement(view, at, body) {
        return None;
    }
    let chain = chain(view, at, body.last)?;
    let is_end = view.is(chain.last + 1, Operator::Semicolon)
        || (!view.is_rust()
            && (view.is_break(chain.last + 1) || view.is(chain.last + 1, Operator::BraceClose)));
    if !is_end || is_idle(view, &chain) {
        return None;
    }
    let was = view.flat(at, chain.last)?;
    // The semicolon goes with it: `if ... { f(); }` has no value.
    let last = chain.last + usize::from(view.is_rust());
    Some(Place {
        kind: MutantKind::LeftOutCall,
        line: view.line(at),
        function: view.words(body.name).to_owned(),
        advice: format!("write a test that fails without `{was}`"),
        was,
        now: String::new(),
        edit: Ok(Edit {
            whole: view.bytes(at, last),
            shape: Shape::LeftOut,
        }),
    })
}

/// True when a statement starts at `at`.
pub(super) fn starts_statement(view: &View<'_>, at: usize, body: &Body) -> bool {
    if at == body.first {
        return true;
    }
    let before = at - 1;
    if view.is_python() {
        return view.is_break(before) || view.is(before, Operator::Semicolon);
    }
    let is_edge = [
        Operator::Semicolon,
        Operator::BraceOpen,
        Operator::BraceClose,
    ];
    is_edge.iter().any(|edge| view.is(before, *edge)) || view.is_break(before)
}

/// A name with calls, fields and indexes behind it.
struct Chain {
    /// The name of the last call.
    name: usize,
    /// The name before that one.
    of: Option<usize>,
    last: usize,
}

/// The chain from `at` on, when it ends with a call.
fn chain(view: &View<'_>, at: usize, limit: usize) -> Option<Chain> {
    let mut own = Chain {
        name: at,
        of: None,
        last: at,
    };
    if !is_name(view, at) {
        return None;
    }
    let (mut name, mut of) = (at, None);
    let mut ends_with_call = false;
    let mut next = at + 1;
    while next < limit {
        #[expect(
            clippy::wildcard_enum_match_arm,
            reason = "each other one ends the chain"
        )]
        match view.operator(next)? {
            Operator::Dot | Operator::PathSeparator if is_name(view, next + 1) => {
                (of, name) = (Some(name), next + 1);
                ends_with_call = false;
                next += 1;
            }
            // `::<T>`.
            Operator::PathSeparator if view.is(next + 1, Operator::Less) => {
                next = after_types(view, next + 1, limit)?;
            }
            Operator::ParenOpen => {
                next = view.mate(next)?;
                ends_with_call = true;
                (own.name, own.of) = (name, of);
            }
            Operator::BracketOpen => {
                next = view.mate(next)?;
                ends_with_call = false;
            }
            Operator::Question => {}
            _ => break,
        }
        own.last = next;
        next += 1;
        if view.is_break(next) {
            break;
        }
    }
    ends_with_call.then_some(own)
}

/// The `>` that closes the `<` at `open`.
fn after_types(view: &View<'_>, open: usize, limit: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for at in open..limit {
        match view.operator(at) {
            Some(Operator::Less) => depth += 1,
            Some(Operator::Greater) => depth = depth.checked_sub(1)?,
            Some(Operator::ShiftRight) => depth = depth.checked_sub(2)?,
            Some(Operator::Semicolon) => return None,
            Some(_) | None => {}
        }
        if depth == 0 {
            return Some(at);
        }
    }
    None
}

fn is_name(view: &View<'_>, at: usize) -> bool {
    // `self`, `Self`, `super` and `crate` are reserved words in Rust.
    view.kind(at) == TokenKind::Name
        || (view.kind(at) == TokenKind::Keyword
            && ["self", "Self", "super", "crate"].contains(&view.words(at)))
}

fn is_idle(view: &View<'_>, chain: &Chain) -> bool {
    let name = view.words(chain.name).to_ascii_lowercase();
    IDLE.contains(&name.as_str()) || tells(view, chain)
}

fn tells(view: &View<'_>, chain: &Chain) -> bool {
    let of = chain.of.map_or("", |of| view.words(of));
    is_output(&view.words(chain.name).to_ascii_lowercase()) || is_logger(of)
}

/// True when the body is one call that only tells people something.
pub(super) fn only_tells(view: &View<'_>, first: usize, body: &Body) -> bool {
    let is_macro = view.is_rust()
        && view.is(first + 1, Operator::Not)
        && is_output(&view.words(first).to_ascii_lowercase());
    let last = if is_macro {
        view.mate(first + 2)
    } else {
        chain(view, first, body.last)
            .filter(|own| tells(view, own))
            .map(|own| own.last)
    };
    let Some(mut next) = last.map(|last| last + 1) else {
        return false;
    };
    while next < body.last && (view.is(next, Operator::Semicolon) || view.is_break(next)) {
        next += 1;
    }
    next >= body.last && !view.is_word(first, Keyword::Return)
}
