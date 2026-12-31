//! A comparison that only chooses between its two sides: `if a < b { b } else { a }`. Where both are
//! equal, each way gives the same, so no test can notice a moved edge.

use super::view::View;
use crate::engine::facts::{Keyword, Operator, TokenKind};

/// The words of a piece of code, with `;` between statements.
type Words<'a> = Vec<&'a str>;

/// The comparison from token `first` to `last`, with its operator at `at`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Comparison {
    pub(super) first: usize,
    pub(super) at: usize,
    pub(super) last: usize,
}

/// True when both ways behind the comparison do the same where its two sides are equal. A chain such
/// as `if a < low { return low } else if a > high { return high }; return a` counts too, though it
/// differs when `low` is above `high`.
pub(super) fn is_only_a_choice(view: &View<'_>, own: Comparison, end: usize) -> bool {
    let Some(sides) = Sides::new(view, own) else {
        return false;
    };
    let after = own.last + 1;
    if view.is_python() && view.is_word(after, Keyword::Else) {
        return is_inline(view, own, &sides);
    }
    let has_bracket = view.is(own.first - 1, Operator::ParenOpen) && view.mate(after).is_some();
    let (head, open) = if has_bracket {
        (own.first.saturating_sub(2), after + 1)
    } else {
        (own.first - 1, after)
    };
    if !view.is_word(head, Keyword::If) && !view.is_word(head, Keyword::Elif) {
        return false;
    }
    let Some((then, next)) = block(view, open, end) else {
        return false;
    };
    let then = sides.joined(&then);
    if let Some(place) = then.iter().position(|word| *word == "=") {
        let (to, from) = (&then[..place], &then[place + 1..]);
        // `low = a`: where both are equal, nothing changes.
        return to == from && !has_else(view, next);
    }
    is_same_below(view, &sides, &then, (next, end))
}

/// `a if a < b else b`.
fn is_inline(view: &View<'_>, own: Comparison, sides: &Sides<'_>) -> bool {
    let size = |words: &[&str]| words.len();
    let (one, two) = (size(&sides.one), size(&sides.two));
    // Only a side itself: where a longer value begins is not clear.
    [(one, two), (two, one)].iter().any(|(before, behind)| {
        let Some(start) = (own.first - 1).checked_sub(*before) else {
            return false;
        };
        let from = own.last + 2;
        let first = words(view, start, own.first - 1);
        let second = words(view, from, from + behind);
        let ends = matches!(
            view.operator(from + behind),
            Some(Operator::ParenClose | Operator::BracketClose | Operator::Comma)
        );
        let is_whole = (ends || view.is_break(from + behind)) && is_start(view, start);
        is_whole
            && view.is_word(own.first - 1, Keyword::If)
            && sides.joined(&first) == sides.one
            && sides.joined(&second) == sides.one
    })
}

/// True when a value starts at `at` and is no part of a longer one.
fn is_start(view: &View<'_>, at: usize) -> bool {
    at.checked_sub(1).is_none_or(|before| {
        view.is_break(before)
            || view.is_word(before, Keyword::Return)
            || matches!(
                view.operator(before),
                Some(Operator::Equal | Operator::ParenOpen | Operator::Comma)
            )
    })
}

/// True when the code from `at` on gives the value `then` too. Steps between them may only choose the
/// other side of a comparison with the same value.
fn is_same_below(
    view: &View<'_>,
    sides: &Sides<'_>,
    then: &[&str],
    (at, end): (usize, usize),
) -> bool {
    let value = without_return(then);
    let mut at = at;
    let mut has_else = false;
    while at < end {
        if view.is_break(at) {
            at += 1;
        } else if view.is_word(at, Keyword::Else) {
            has_else = true;
            at += 1;
            if !view.is_word(at, Keyword::If) {
                let last = block(view, at, end);
                return last.is_some_and(|(own, _)| without_return(&sides.joined(&own)) == value);
            }
        } else if view.is_word(at, Keyword::If) || view.is_word(at, Keyword::Elif) {
            has_else |= view.is_word(at, Keyword::Elif);
            let returns = then.first() == Some(&"return");
            let Some(open) = (at..end).find(|own| is_open(view, *own)) else {
                return false;
            };
            let Some((step, next)) = block(view, open, end) else {
                return false;
            };
            let asked = sides.joined(&words(view, at + 1, open));
            let step = sides.joined(&step);
            let is_choice = is_side(&asked, without_return(&step), value);
            if !is_choice || !(has_else || returns) {
                return false;
            }
            at = next;
        } else {
            // The last value of a function in Rust needs no word.
            let is_value = view.is_word(at, Keyword::Return) || view.is_rust();
            let returns = then.first() == Some(&"return") && is_value;
            let last =
                (at..end).find(|own| view.is_break(*own) || view.is(*own, Operator::Semicolon));
            let own = words(view, at, last.unwrap_or(end));
            return returns && without_return(&sides.joined(&own)) == value;
        }
    }
    false
}

/// True when `asked` compares `value` with `step`, in any order.
fn is_side(asked: &[&str], step: &[&str], value: &[&str]) -> bool {
    let Some(place) = asked
        .iter()
        .position(|word| ["<", "<=", ">", ">="].contains(word))
    else {
        return false;
    };
    let bare = |own: &[&str]| -> Vec<String> {
        let kept = own.iter().filter(|word| !["(", ")"].contains(*word));
        kept.map(|word| (*word).to_owned()).collect()
    };
    let (left, right) = (bare(&asked[..place]), bare(&asked[place + 1..]));
    let (step, value) = (bare(step), bare(value));
    (left == value && right == step) || (left == step && right == value)
}

fn without_return<'a, 'b>(words: &'a [&'b str]) -> &'a [&'b str] {
    words.strip_prefix(&["return"]).unwrap_or(words)
}

fn has_else(view: &View<'_>, at: usize) -> bool {
    view.is_word(at, Keyword::Else) || view.is_word(at, Keyword::Elif)
}

fn is_open(view: &View<'_>, at: usize) -> bool {
    let open = if view.is_python() {
        Operator::Colon
    } else {
        Operator::BraceOpen
    };
    view.is(at, open)
}

/// The words of the block that opens at `open`, and the token behind it.
fn block<'a>(view: &'a View<'_>, open: usize, end: usize) -> Option<(Words<'a>, usize)> {
    if !is_open(view, open) {
        return None;
    }
    if !view.is_python() {
        let close = view.mate(open)?;
        return Some((words(view, open + 1, close), close + 1));
    }
    let mut depth = 0;
    for at in open + 1..=end {
        let kind = view.kind(at);
        if kind == TokenKind::Indent {
            depth += 1;
        } else if kind == TokenKind::Dedent && depth == 1 {
            return Some((words(view, open + 1, at), at + 1));
        } else if kind == TokenKind::Dedent {
            depth -= 1;
        }
    }
    // The last block of the function ends with it.
    (depth == 1).then(|| (words(view, open + 1, end + 1), end + 1))
}

/// The words from token `first` up to `end`, which is not one of them.
fn words<'a>(view: &'a View<'_>, first: usize, end: usize) -> Words<'a> {
    let mut all: Words<'a> = Vec::new();
    for at in first..end {
        let is_end = view.is_break(at) || view.is(at, Operator::Semicolon);
        if !is_end {
            all.push(view.words(at));
        } else if all.last().is_some_and(|last| *last != ";") {
            all.push(";");
        }
    }
    all.pop_if(|last| *last == ";");
    all
}

/// The two sides of the comparison.
struct Sides<'a> {
    one: Words<'a>,
    two: Words<'a>,
}

impl<'a> Sides<'a> {
    /// `None` when a side does something: asked a second time, it can give another value.
    fn new(view: &'a View<'_>, own: Comparison) -> Option<Self> {
        let does = |at: usize| view.is(at, Operator::ParenOpen);
        if own.first == 0 || (own.first..=own.last).any(does) {
            return None;
        }
        Some(Self {
            one: words(view, own.first, own.at),
            two: words(view, own.at + 1, own.last + 1),
        })
    }

    /// `words` where both sides are equal: the first one stands for the second.
    fn joined<'b>(&self, words: &[&'b str]) -> Vec<&'b str>
    where
        'a: 'b,
    {
        let mut all: Vec<&'b str> = Vec::new();
        let mut at = 0;
        while at < words.len() {
            let is_field = all.last() == Some(&".");
            if !is_field && words[at..].starts_with(&self.two) {
                all.extend(&self.one);
                at += self.two.len();
            } else {
                all.push(words[at]);
                at += 1;
            }
        }
        all
    }
}
