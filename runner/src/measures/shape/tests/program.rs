//! Made programs, written in each language, and what the published definitions say about them.
//!
//! A line has spaces between all of its tokens, so that a split at spaces is the second lexer. The
//! rest is counted on the program and not on its text.

use std::collections::BTreeSet;

use crate::fixture::Random;

/// A statement.
pub(super) enum Part {
    Call,
    Assign,
    Return,
    /// As many conditions as the number, joined by "and".
    If(usize, Vec<Part>, Option<Vec<Part>>),
    Loop(Vec<Part>),
    /// The last one is for the rest.
    Switch(Vec<Vec<Part>>),
}

pub(super) const LANGUAGES: [&str; 4] = ["rs", "py", "ts", "go"];

/// A block with up to four statements.
pub(super) fn block(random: &mut Random, deepest: u32) -> Vec<Part> {
    let count = random.below(4) + 1;
    (0..count).map(|_| part(random, deepest)).collect()
}

fn part(random: &mut Random, deepest: u32) -> Part {
    if deepest == 0 {
        return if random.below(2) == 0 {
            Part::Call
        } else {
            Part::Assign
        };
    }
    let inside = deepest - 1;
    match random.below(8) {
        0 | 1 => Part::Call,
        2 => Part::Assign,
        3 => Part::Return,
        4 | 5 => {
            let joined = random.below(3) as usize + 1;
            let then = block(random, inside);
            let other = (random.below(2) == 0).then(|| block(random, inside));
            Part::If(joined, then, other)
        }
        6 => Part::Loop(block(random, inside)),
        _ => {
            let arms = random.below(3) + 2;
            Part::Switch((0..arms).map(|_| block(random, inside)).collect())
        }
    }
}

/// The lines of a function with this body.
pub(super) fn written(body: &[Part], language: &str) -> Vec<String> {
    let head = match language {
        "rs" => "fn run ( ) {",
        "py" => "def run ( ) :",
        "ts" => "function run ( ) {",
        _ => "func run ( ) {",
    };
    let mut lines = vec![head.to_owned()];
    write(body, language, 1, &mut lines);
    close(language, 0, &mut lines);
    lines
}

fn close(language: &str, depth: usize, lines: &mut Vec<String>) {
    if language != "py" {
        lines.push(format!("{}}}", "    ".repeat(depth)));
    }
}

fn write(body: &[Part], language: &str, depth: usize, lines: &mut Vec<String>) {
    let space = "    ".repeat(depth);
    let is_python = language == "py";
    let open = if is_python { ":" } else { "{" };
    let end = if matches!(language, "rs" | "ts") {
        " ;"
    } else {
        ""
    };
    for part in body {
        match part {
            Part::Call => lines.push(format!("{space}work ( ){end}")),
            Part::Assign => lines.push(format!("{space}sum = 7{end}")),
            Part::Return => lines.push(format!("{space}return{end}")),
            Part::If(joined, then, other) => {
                let and = if is_python { " and " } else { " && " };
                let test = vec!["ready"; *joined].join(and);
                let test = if language == "ts" {
                    format!("( {test} )")
                } else {
                    test
                };
                lines.push(format!("{space}if {test} {open}"));
                write(then, language, depth + 1, lines);
                if let Some(other) = other {
                    let before = if is_python { "" } else { "} " };
                    lines.push(format!("{space}{before}else {open}"));
                    write(other, language, depth + 1, lines);
                }
                close(language, depth, lines);
            }
            Part::Loop(inside) => {
                let head = match language {
                    "go" => "for ready",
                    "ts" => "while ( ready )",
                    _ => "while ready",
                };
                lines.push(format!("{space}{head} {open}"));
                write(inside, language, depth + 1, lines);
                close(language, depth, lines);
            }
            Part::Switch(arms) => {
                let head = match language {
                    "rs" | "py" => "match key",
                    "ts" => "switch ( key )",
                    _ => "switch key",
                };
                lines.push(format!("{space}{head} {open}"));
                for (at, arm) in arms.iter().enumerate() {
                    let is_last = at + 1 == arms.len();
                    let label = match (language, is_last) {
                        ("rs", false) => format!("{at} => {{"),
                        ("rs", true) => "_ => {".to_owned(),
                        ("py", true) => "case _ :".to_owned(),
                        ("ts", true) => "default : {".to_owned(),
                        ("go", true) => "default :".to_owned(),
                        ("ts", false) => format!("case {at} : {{"),
                        _ => format!("case {at} :"),
                    };
                    lines.push(format!("{space}    {label}"));
                    write(arm, language, depth + 2, lines);
                    if language == "ts" {
                        lines.push(format!("{space}        break ;"));
                    }
                    if matches!(language, "rs" | "ts") {
                        close(language, depth + 1, lines);
                    }
                }
                close(language, depth, lines);
            }
        }
    }
}

/// `McCabe`: one more than the ways that each part adds. `and` counts as one when `strict`.
pub(super) fn cyclomatic(body: &[Part], and: usize) -> usize {
    1 + added(body, and)
}

fn added(body: &[Part], and: usize) -> usize {
    let of_part = |part: &Part| match part {
        Part::Call | Part::Assign | Part::Return => 0,
        Part::If(joined, then, other) => {
            let other = other.as_deref().unwrap_or_default();
            1 + (joined - 1) * and + added(then, and) + added(other, and)
        }
        Part::Loop(inside) => 1 + added(inside, and),
        Part::Switch(arms) => {
            let inside = arms.iter().map(|arm| added(arm, and));
            arms.len() - 1 + inside.sum::<usize>()
        }
    };
    body.iter().map(of_part).sum()
}

fn blocks(part: &Part) -> Vec<&[Part]> {
    match part {
        Part::Call | Part::Assign | Part::Return => Vec::new(),
        Part::If(_, then, other) => {
            let other = other.iter().map(Vec::as_slice);
            std::iter::once(then.as_slice()).chain(other).collect()
        }
        Part::Loop(inside) => vec![inside],
        Part::Switch(arms) => arms.iter().map(Vec::as_slice).collect(),
    }
}

/// The most blocks that stand in each other.
pub(super) fn depth(body: &[Part]) -> usize {
    let of_part = |part: &Part| {
        let inside = blocks(part).into_iter().map(depth);
        inside.max().map_or(0, |deepest| deepest + 1)
    };
    body.iter().map(of_part).max().unwrap_or(0)
}

/// Campbell: a point and the depth for each branch, one for an `else` and one for a run of `and`.
pub(super) fn cognitive(body: &[Part], depth: usize) -> usize {
    let of_part = |part: &Part| {
        let inside: usize = blocks(part)
            .into_iter()
            .map(|block| cognitive(block, depth + 1))
            .sum();
        inside
            + match part {
                Part::Call | Part::Assign | Part::Return => 0,
                Part::If(joined, _, other) => {
                    1 + depth + usize::from(other.is_some()) + usize::from(*joined > 1)
                }
                Part::Loop(_) | Part::Switch(_) => 1 + depth,
            }
    };
    body.iter().map(of_part).sum()
}

/// Every way through the body, written down one by one: those that go on and those that leave. A
/// loop runs once or not at all.
pub(super) fn ways(body: &[Part]) -> (Vec<String>, Vec<String>) {
    let mut open = vec![String::new()];
    let mut left = Vec::new();
    for (at, part) in body.iter().enumerate() {
        let (on, out) = ways_of(part);
        let join = |start: &String, more: &String| format!("{start}/{at}{more}");
        let pairs = |more: &[String]| {
            let all = open
                .iter()
                .flat_map(|start| more.iter().map(move |own| (start, own)));
            all.map(|(start, own)| join(start, own)).collect::<Vec<_>>()
        };
        left.extend(pairs(&out));
        open = pairs(&on);
    }
    (open, left)
}

fn ways_of(part: &Part) -> (Vec<String>, Vec<String>) {
    let block = |name: &str, body: &[Part]| {
        let (on, out) = ways(body);
        let named = |ways: Vec<String>| {
            let named = ways.into_iter().map(|way| format!("{name}[{way}]"));
            named.collect::<Vec<_>>()
        };
        (named(on), named(out))
    };
    match part {
        Part::Call | Part::Assign => (vec![String::new()], Vec::new()),
        Part::Return => (Vec::new(), vec![String::new()]),
        Part::If(joined, then, other) => {
            let (mut on, mut out) = block("then", then);
            for failed in 0..*joined {
                let (more, gone) = block(&format!("no{failed}"), other.as_deref().unwrap_or(&[]));
                on.extend(more);
                out.extend(gone);
            }
            (on, out)
        }
        Part::Loop(inside) => {
            let (mut on, out) = block("once", inside);
            on.push("never".to_owned());
            (on, out)
        }
        Part::Switch(arms) => {
            let (mut on, mut out) = (Vec::new(), Vec::new());
            for (at, arm) in arms.iter().enumerate() {
                let (more, gone) = block(&at.to_string(), arm);
                on.extend(more);
                out.extend(gone);
            }
            (on, out)
        }
    }
}

/// Fitzpatrick: assignments, calls and conditions.
pub(super) fn abc(body: &[Part]) -> [usize; 3] {
    let mut sum = [0, 0, 0];
    for part in body {
        let own = match part {
            Part::Call => [0, 1, 0],
            Part::Assign => [1, 0, 0],
            Part::Return => [0, 0, 0],
            Part::If(joined, ..) => [0, 0, *joined],
            Part::Loop(_) => [0, 0, 1],
            Part::Switch(arms) => [0, 0, arms.len() - 1],
        };
        let inside = blocks(part).into_iter().map(abc);
        for counts in std::iter::once(own).chain(inside) {
            for (all, count) in sum.iter_mut().zip(counts) {
                *all += count;
            }
        }
    }
    sum
}

/// Halstead: the length and the different ones of what stands between the spaces.
#[expect(clippy::cast_precision_loss, reason = "the programs are small")]
pub(super) fn volume(lines: &[String]) -> f64 {
    let tokens = lines.iter().flat_map(|line| line.split_whitespace());
    let all: Vec<&str> = tokens.collect();
    let different: BTreeSet<&str> = all.iter().copied().collect();
    all.len() as f64 * (different.len() as f64).log2()
}
