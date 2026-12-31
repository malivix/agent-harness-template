//! Conditions: turned round, `and` for `or`, and the edges of comparisons.

use super::calls::starts_statement;
use super::choice::{Comparison, is_only_a_choice};
use super::view::{Body, View};
use crate::engine::facts::{Keyword, Operator, TokenKind};
use crate::mutants::place::{Edit, Shape};
use crate::mutants::{MutantKind, Place};

/// `if x` becomes `if !x`, for an `if` at `at` without a comparison.
pub(super) fn turned(view: &View<'_>, at: usize, body: &Body) -> Option<Place> {
    let is_if = view.is_word(at, Keyword::If) || view.is_word(at, Keyword::Elif);
    // In Python an `if` can also stand inside of an expression.
    if !is_if || (view.is_python() && !starts_statement(view, at, body)) {
        return None;
    }
    let (first, last) = condition(view, at, body.last)?;
    let is_simple = (first..=last).all(|own| {
        comparison(view, own).is_none()
            && !view.is_word(own, Keyword::Let)
            && !["is", "in"].contains(&view.words(own))
            && view.words(own) != "cfg"
    });
    if !is_simple {
        return None;
    }
    let was = view.flat(first, last)?;
    let not = if view.is_python() { "not " } else { "!" };
    let is_one = (first..last).all(|own| is_tight(view, own));
    let now = if is_one {
        format!("{not}{was}")
    } else {
        format!("{not}({was})")
    };
    Some(Place {
        kind: MutantKind::TurnedCondition,
        line: view.line(at),
        function: view.words(body.name).to_owned(),
        advice: format!("write one test where `{was}` is true and one where it is false"),
        was,
        now,
        edit: Ok(Edit {
            whole: view.bytes(first, last),
            shape: Shape::Turned,
        }),
    })
}

/// True for a token that binds closer than `!`.
fn is_tight(view: &View<'_>, at: usize) -> bool {
    match view.kind(at) {
        TokenKind::Keyword => view.words(at) == "self",
        TokenKind::Operator => !matches!(
            view.operator(at),
            Some(Operator::And | Operator::Or | Operator::Not)
        ),
        TokenKind::Name | TokenKind::Number | TokenKind::Text => true,
        TokenKind::LineEnd
        | TokenKind::Indent
        | TokenKind::Dedent
        | TokenKind::Lifetime
        | TokenKind::TemplateStart
        | TokenKind::TemplateEnd
        | TokenKind::Markup
        | TokenKind::End => false,
    }
}

/// The condition behind the `if` at `at`. In Go a statement can stand before it.
fn condition(view: &View<'_>, at: usize, limit: usize) -> Option<(usize, usize)> {
    let mut first = at + 1;
    let mut next = first;
    while next < limit {
        let is_end = if view.is_python() {
            view.is(next, Operator::Colon)
        } else {
            view.is(next, Operator::BraceOpen) || view.is(next, Operator::FatArrow)
        };
        if is_end {
            return (next > first).then(|| (first, next - 1));
        }
        if view.is(next, Operator::Semicolon) {
            first = next + 1;
        }
        next = view.mate(next).filter(|mate| *mate > next).unwrap_or(next) + 1;
    }
    None
}

/// `a and b` becomes `a or b`, for the operator at `at`.
pub(super) fn and_or(view: &View<'_>, at: usize, body: &Body) -> Option<Place> {
    let is_and = is_and(view, at);
    if !is_and && !is_or(view, at) {
        return None;
    }
    let level = if is_and { Level::And } else { Level::Or };
    let first = left(view, at, body.first, level)?;
    let last = right(view, at, body.last, level)?;
    let has_let = |from: usize, to: usize| (from..=to).any(|own| view.is_word(own, Keyword::Let));
    if has_let(first, last) || is_let_chain(view, first, body) {
        return None;
    }
    let (one, two) = (view.flat(first, at - 1)?, view.flat(at + 1, last)?);
    let own = view.words(at);
    let other = match (view.is_python(), is_and) {
        (true, true) => "or",
        (true, false) => "and",
        (false, true) => "||",
        (false, false) => "&&",
    };
    Some(Place {
        kind: MutantKind::AndOr,
        line: view.line(at),
        function: view.words(body.name).to_owned(),
        was: format!("{one} {own} {two}"),
        now: format!("{one} {other} {two}"),
        advice: format!("write a test where only one of `{one}` and `{two}` is true"),
        edit: Ok(Edit {
            whole: view.bytes(first, last),
            shape: Shape::Instead(format!("({one}) {other} ({two})")),
        }),
    })
}

fn is_and(view: &View<'_>, at: usize) -> bool {
    view.is(at, Operator::And) || view.is_word(at, Keyword::And)
}

fn is_or(view: &View<'_>, at: usize) -> bool {
    view.is(at, Operator::Or) || view.is_word(at, Keyword::Or)
}

/// True when the expression from `first` on belongs to an `if let` or a `while let`, whose parts are
/// no values.
fn is_let_chain(view: &View<'_>, first: usize, body: &Body) -> bool {
    if !view.is_rust() {
        return false;
    }
    let mut at = first;
    while at > body.first {
        at -= 1;
        if view.is_word(at, Keyword::Let) {
            return true;
        }
        if ["if", "while"].contains(&view.words(at)) || is_statement_edge(view, at) {
            return false;
        }
        at = view.mate(at).filter(|mate| *mate < at).unwrap_or(at);
    }
    false
}

fn is_statement_edge(view: &View<'_>, at: usize) -> bool {
    view.is_break(at)
        || matches!(
            view.operator(at),
            Some(
                Operator::Semicolon
                    | Operator::BraceOpen
                    | Operator::BraceClose
                    | Operator::ParenOpen
                    | Operator::BracketOpen
            )
        )
}

/// The comparison at `at`, with the one that differs only at its edge.
fn comparison(view: &View<'_>, at: usize) -> Option<(Operator, Operator)> {
    let own = view.operator(at)?;
    #[expect(clippy::wildcard_enum_match_arm, reason = "no other one compares")]
    let other = match own {
        Operator::Less => Operator::LessOrEqual,
        Operator::LessOrEqual => Operator::Less,
        Operator::Greater => Operator::GreaterOrEqual,
        Operator::GreaterOrEqual => Operator::Greater,
        Operator::Same => Operator::Different,
        Operator::Different => Operator::Same,
        _ => return None,
    };
    // `Vec<u8>` has no spaces, and every formatter puts them around a comparison.
    let is_free = |one: usize, two: usize| view.bytes(one, one).end < view.bytes(two, two).start;
    let is_real = !view.is_rust() || (at > 0 && is_free(at - 1, at) && is_free(at, at + 1));
    is_real.then_some((own, other))
}

/// The comparison at `at` with its edge moved.
pub(super) fn edge(view: &View<'_>, at: usize, body: &Body) -> Option<Place> {
    let (own, other) = comparison(view, at)?;
    let first = left(view, at, body.first, Level::Comparison)?;
    let last = right(view, at, body.last, Level::Comparison)?;
    let name = view.words(body.name);
    if ["Less", "cmp", "partial_cmp", "__lt__", "compare"].contains(&name) {
        return None;
    }
    let (one, two) = (view.flat(first, at - 1)?, view.flat(at + 1, last)?);
    let (own_text, mut other) = (own.text(), other.text());
    let is_equal = matches!(own, Operator::Same | Operator::Different);
    let mut advice = if is_equal {
        format!("write a test that fails when `{one}` {own_text} `{two}` is turned round")
    } else {
        format!("write a test where `{one}` equals `{two}`")
    };
    // `>= 0` is always true for a length. The other side of the same edge says more.
    let is_never_below = (own == Operator::Greater && two == "0" && is_length(&one))
        || (own == Operator::Less && one == "0" && is_length(&two));
    let compared = Comparison { first, at, last };
    if !is_equal && !is_never_below && is_only_a_choice(view, compared, body.last) {
        return None;
    }
    if is_never_below {
        other = Operator::Same.text();
        advice = format!("write one test where `{one} {own_text} {two}` is true and one where not");
    }
    Some(Place {
        kind: MutantKind::Edge,
        line: view.line(at),
        function: name.to_owned(),
        was: format!("{one} {own_text} {two}"),
        now: format!("{one} {other} {two}"),
        advice,
        edit: Ok(Edit {
            whole: view.bytes(first, last),
            shape: Shape::Instead(format!("{one} {other} {two}")),
        }),
    })
}

/// True for an expression that counts something: `x.len()`, `len(x)`.
fn is_length(text: &str) -> bool {
    text.starts_with("len(")
        || ["len()", "count()", "Len()", "size()", ".length"]
            .iter()
            .any(|end| text.ends_with(end))
}

/// Which operator an operand belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Level {
    Comparison,
    And,
    Or,
}

/// The first token of the operand before the operator at `at`. `None` when its start is not clear.
fn left(view: &View<'_>, at: usize, first: usize, level: Level) -> Option<usize> {
    let mut start = at;
    while start > first {
        let before = start - 1;
        if view.is(before, Operator::BraceClose) && view.is_rust() {
            // A block before it is a statement of its own: `if a { b } c < d`.
            let goes_on = view.is(start, Operator::Dot) || view.is(start, Operator::Question);
            if !goes_on {
                break;
            }
        }
        if let Some(mate) = view.mate(before) {
            if mate > before {
                break;
            }
            start = mate;
            continue;
        }
        let ends_parameters = view.is_rust()
            && view.is(before, Operator::BitOr)
            && is_after_parameters(view, before, first);
        // `a && b && c` is `(a && b) && c`.
        let is_same = (level == Level::And && is_and(view, before))
            || (level == Level::Or && is_or(view, before));
        match edge_of(view, before, level) {
            Edge::Inside if !ends_parameters => start = before,
            Edge::End if is_same => start = before,
            Edge::Inside | Edge::End => break,
            Edge::Unclear => return None,
        }
    }
    (start < at).then_some(start)
}

/// True when the `|` at `bar` ends the parameters of a closure.
fn is_after_parameters(view: &View<'_>, bar: usize, first: usize) -> bool {
    let mut at = bar;
    while at > first {
        at -= 1;
        if view.is(at, Operator::BitOr) {
            let before = at.checked_sub(1);
            return before.is_none_or(|before| {
                view.is_word(before, Keyword::Move)
                    || matches!(
                        view.operator(before),
                        Some(
                            Operator::ParenOpen
                                | Operator::Comma
                                | Operator::Equal
                                | Operator::BraceOpen
                                | Operator::FatArrow
                        )
                    )
            });
        }
        at = view.mate(at).filter(|mate| *mate < at).unwrap_or(at);
    }
    false
}

/// The last token of the operand behind the operator at `at`.
fn right(view: &View<'_>, at: usize, last: usize, level: Level) -> Option<usize> {
    let mut next = at + 1;
    while next <= last {
        if view.is(next, Operator::BraceOpen) && !view.is_python() {
            // The block of an `if`, or a value such as `Point { x: 1 }`.
            if !is_in_head(view, at) {
                return None;
            }
            break;
        }
        if let Some(mate) = view.mate(next) {
            if mate < next {
                break;
            }
            next = mate + 1;
            continue;
        }
        match edge_of(view, next, level) {
            Edge::Inside => next += 1,
            Edge::End => break,
            Edge::Unclear => return None,
        }
    }
    (next > at + 1).then_some(next - 1)
}

/// What a token means for an operand beside it.
enum Edge {
    Inside,
    End,
    /// `a < b < c`, or a form that is not known here.
    Unclear,
}

fn edge_of(view: &View<'_>, at: usize, level: Level) -> Edge {
    if is_or(view, at) || view.is_break(at) {
        return Edge::End;
    }
    if is_and(view, at) {
        return if level == Level::Or {
            Edge::Inside
        } else {
            Edge::End
        };
    }
    if view.kind(at) == TokenKind::Keyword {
        return edge_of_word(view, at, level);
    }
    if comparison(view, at).is_some() {
        return if level == Level::Comparison {
            Edge::Unclear
        } else {
            Edge::Inside
        };
    }
    let ends = matches!(
        view.operator(at),
        Some(
            Operator::Comma
                | Operator::Semicolon
                | Operator::Colon
                | Operator::Equal
                | Operator::Define
                | Operator::FatArrow
                | Operator::Range
                | Operator::RangeInclusive
                | Operator::PlusEqual
                | Operator::MinusEqual
                | Operator::BitAndEqual
                | Operator::BitOrEqual
                | Operator::CaretEqual
        )
    );
    if ends { Edge::End } else { Edge::Inside }
}

fn edge_of_word(view: &View<'_>, at: usize, level: Level) -> Edge {
    const INSIDE: [&str; 17] = [
        "self",
        "Self",
        "super",
        "crate",
        "true",
        "false",
        "True",
        "False",
        "None",
        "await",
        "mut",
        "ref",
        "dyn",
        "const",
        "map",
        "struct",
        "interface",
    ];
    let word = view.words(at);
    let is_whole = level != Level::Comparison;
    if INSIDE.contains(&word)
        || (word == "as" && view.is_rust())
        || (is_whole && ["not", "in", "is"].contains(&word))
    {
        Edge::Inside
    } else if ["in", "is"].contains(&word) {
        Edge::Unclear
    } else {
        Edge::End
    }
}

/// True when `at` stands in the head of an `if`, a loop or a `match`.
fn is_in_head(view: &View<'_>, at: usize) -> bool {
    let mut at = at;
    while at > 0 {
        at -= 1;
        if view.kind(at) == TokenKind::Keyword
            && ["if", "while", "match", "for", "switch"].contains(&view.words(at))
        {
            return true;
        }
        // The head of a Go loop has semicolons of its own.
        let is_edge = is_statement_edge(view, at) && !view.is(at, Operator::Semicolon);
        if is_edge && view.mate(at).is_none_or(|mate| mate > at) {
            return false;
        }
        at = view.mate(at).filter(|mate| *mate < at).unwrap_or(at);
    }
    false
}
