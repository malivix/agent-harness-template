//! New type escapes and suppressions of all rules, without a reason in a comment.

use std::collections::BTreeMap;

use super::source::Source;
use super::{Changed, Found, TESTS, has_word};
use crate::checks::duplicates::code::{Language, product_and_tests};

const ESCAPE: &str = "new type escape";
const BLANKET: &str = "blanket suppression";
/// A stand-in object in a test needs one more often, so it has its own level.
const IN_TEST: &str = "escape in a test";

/// The comments that turn type checking off. One that names its rule, `type: ignore[arg]`, is none.
#[rustfmt::skip]
pub(crate) const ESCAPES: &[&str] = &[
    "type: ignore", "type:ignore", "pyright: ignore", "mypy: ignore-errors", "@ts-ignore",
    "@ts-expect-error", "@ts-nocheck",
];

/// The comments that turn all rules off, when no rule follows.
#[rustfmt::skip]
pub(crate) const BLANKETS: &[&str] = &[
    "noqa", "ruff: noqa", "flake8: noqa", "pylint: disable", "nosec", "nolint", "eslint-disable",
    "eslint-disable-line", "eslint-disable-next-line", "oxlint-disable", "oxlint-disable-next-line",
];

/// The fewest words of a reason. Nobody can tell from the text whether it is a good one.
pub(super) const REASON: usize = 3;

/// The measure, the text and the line.
type Silence = (&'static str, String, u32);

/// The measure, the file and the text.
type Group<'a> = (&'static str, &'a str, String);

/// The silences in added lines that the change does not only move.
pub(super) fn found(files: &[Changed]) -> Vec<Found> {
    let mut pool: BTreeMap<String, usize> = BTreeMap::new();
    let mut new = Vec::new();
    for file in files {
        for (_, text, _) in silences(file, &file.text.old) {
            *pool.entry(text).or_default() += 1;
        }
        for mut silence in silences(file, &file.text.new) {
            if silence.0 == ESCAPE && has_word(&file.text.path, TESTS) {
                silence.0 = IN_TEST;
            }
            if file.text.added.get(silence.2 as usize - 1) == Some(&true) {
                new.push((file, silence));
            } else if let Some(count) = pool.get_mut(&silence.1) {
                *count = count.saturating_sub(1);
            }
        }
    }
    let mut groups: BTreeMap<Group<'_>, (u32, usize)> = BTreeMap::new();
    for (file, (measure, text, line)) in new {
        if let Some(count) = pool.get_mut(&text).filter(|count| **count > 0) {
            *count -= 1;
        } else {
            groups
                .entry((measure, &file.path, text))
                .or_insert((line, 0))
                .1 += 1;
        }
    }
    let rows = groups
        .into_iter()
        .map(|((measure, path, text), (line, count))| {
            let more = if count > 1 {
                format!(", {count} times")
            } else {
                String::new()
            };
            let place = format!("{path}:{line} `{text}`{more}");
            Found::one(measure, &place).in_source(path.as_ref())
        });
    rows.collect()
}

/// Each directive begins with a literal marker. The other forms need a
/// whole word, even when comments or line breaks separate their tokens.
/// A match here only asks the normal reader to check the file.
fn may_silence(language: Language, text: &str) -> bool {
    let word = match language {
        Language::Rust => text.contains("allow") || text.contains("expect"),
        Language::Script | Language::Component => text.contains("any") || text.contains("unknown"),
        Language::Go | Language::Python | Language::Braces => false,
    };
    word || ESCAPES
        .iter()
        .chain(BLANKETS)
        .any(|&mark| text.contains(mark))
}

/// The silences of one version that give no reason.
fn silences(file: &Changed, text: &str) -> Vec<Silence> {
    let Some(language) = file.language else {
        return Vec::new();
    };
    if !may_silence(language, text) {
        return Vec::new();
    }
    let (mut found, mut reasons, mut end) = (Vec::new(), Vec::new(), (0, 1));
    for parts in product_and_tests(language, text) {
        for part in &parts {
            let start = part.text.as_ptr().addr() - text.as_ptr().addr();
            let breaks = part.gap.matches('\n').count();
            let first = part.line.saturating_sub(u32::try_from(breaks).unwrap_or(0));
            let is_start = start == part.gap.len();
            comments(
                language,
                (part.gap, first, is_start),
                &mut found,
                &mut reasons,
            );
            end = end.max((start + part.text.len(), part.line));
        }
        let source = Source::new(parts);
        let is_typed = !file.path.ends_with("js")
            && !file.path.ends_with("jsx")
            && !(0..source.parts.len()).any(|at| names_any(&source, at));
        for at in 0..source.parts.len() {
            let silence = match language {
                Language::Rust => blanket_allow(&source, at),
                Language::Script | Language::Component if is_typed => any(&source, at),
                Language::Script
                | Language::Component
                | Language::Go
                | Language::Python
                | Language::Braces => None,
            };
            found
                .extend(silence.map(|(measure, name)| (measure, name.to_owned(), source.line(at))));
        }
    }
    let rest = text.get(end.0..).unwrap_or_default();
    comments(
        language,
        (rest, end.1, end.0 == 0),
        &mut found,
        &mut reasons,
    );
    let is_explained = |line: u32| {
        let is_near = |(at, is_alone): &(u32, bool)| {
            // In Go the comment above documents the item.
            *at == line || (*is_alone && at + 1 == line && language != Language::Go)
        };
        reasons.iter().any(is_near)
    };
    found.retain(|(_, _, line)| !is_explained(*line));
    found
}

/// Reads the comments of `gap`, which starts in line `first` or at the start of the file: the
/// silences, and the lines with a reason, each with whether the comment stands alone on its line.
fn comments(
    language: Language,
    (gap, first, is_start): (&str, u32, bool),
    found: &mut Vec<Silence>,
    reasons: &mut Vec<(u32, bool)>,
) {
    let mark = if language == Language::Python {
        " #"
    } else {
        " //"
    };
    let last = gap.matches('\n').count();
    for ((at, line), text) in (0..).zip(first..).zip(gap.split('\n')) {
        let text = text.trim();
        let is_doc = ["///", "//!", "/**", "*"]
            .iter()
            .any(|start| text.starts_with(start));
        for piece in text.split(mark).filter(|_| !is_doc) {
            let piece =
                piece.trim_matches(|sign: char| sign.is_whitespace() || "/*#".contains(sign));
            match directive(piece) {
                Some(Directive::Silent(measure)) => found.push((measure, piece.to_owned(), line)),
                None if is_reason(piece) => reasons.push((line, (at > 0 || is_start) && at < last)),
                Some(Directive::Explained) | None => {}
            }
        }
    }
}

fn is_reason(text: &str) -> bool {
    let words = text.split_whitespace();
    words
        .filter(|word| word.contains(char::is_alphabetic))
        .count()
        >= REASON
}

/// A comment that turns a check off.
enum Directive {
    /// It names a rule or a reason.
    Explained,
    /// It breaks this measure.
    Silent(&'static str),
}

/// `None` for a comment that turns nothing off.
fn directive(text: &str) -> Option<Directive> {
    let after = |marks: &[&str]| {
        let mut rests = marks.iter().filter_map(|mark| text.strip_prefix(mark));
        rests.find(|rest| !rest.starts_with(|sign: char| sign.is_alphanumeric() || sign == '-'))
    };
    if let Some(rest) = after(ESCAPES) {
        let is_named = rest.starts_with('[') || is_reason(rest);
        return Some(if is_named {
            Directive::Explained
        } else {
            Directive::Silent(ESCAPE)
        });
    }
    let rest = after(BLANKETS)?;
    let (names, reason) = rest.split_once("--").unwrap_or((rest, ""));
    let names = names.trim_matches([' ', ':', '=']);
    let is_blanket = matches!(names, "" | "all") && !is_reason(reason);
    Some(if is_blanket {
        Directive::Silent(BLANKET)
    } else {
        Directive::Explained
    })
}

/// `#[allow(warnings)]` and `#[allow(clippy::all)]`, also inside `cfg_attr`.
fn blanket_allow(source: &Source<'_>, at: usize) -> Option<(&'static str, &'static str)> {
    if !matches!(source.text(at), "allow" | "expect") || !matches!(source.before(at, 1), "[" | ",")
    {
        return None;
    }
    let inside = at + 2..source.close(at + 1);
    let has = |word: &str| inside.clone().any(|place| source.text(place) == word);
    let is_clippy =
        |place: usize| source.text(place) == "all" && source.before(place, 3) == "clippy";
    let text = if has("warnings") {
        "allow(warnings)"
    } else if inside.clone().any(is_clippy) {
        "allow(clippy::all)"
    } else {
        return None;
    };
    (!has("reason")).then_some((BLANKET, text))
}

/// `const any = ...`, `(any) => ...`, `import { any }`: in this file `any` is a value.
fn names_any(source: &Source<'_>, at: usize) -> bool {
    let (before, next) = (source.before(at, 1), source.text(at + 1));
    let is_imported = || {
        let open = (0..at).rev().find(|open| source.text(*open) == "{");
        let end = open.map_or(0, |open| source.close(open));
        end > at && source.text(end + 1) == "from"
    };
    source.text(at) == "any"
        && (matches!(before, "const" | "let" | "var" | "function" | "import")
            || (matches!(before, "," | "as") && matches!(next, "," | "}") && is_imported())
            || (before == "{" && matches!(next, "," | "}"))
            || (before == "("
                && matches!(next, "," | ")" | ":" | "=")
                && source.text(at + 2) != "["))
}

/// The type `any` at `at`, or `as unknown as`. A key, a method and a call can have the name too.
fn any(source: &Source<'_>, at: usize) -> Option<(&'static str, &'static str)> {
    #[rustfmt::skip]
    const BEFORE: &[&str] = &["as", "<", ">", ":", "|", "&", ",", "=", "["];
    let (before, word, next) = (source.before(at, 1), source.text(at), source.text(at + 1));
    if (before, word, next) == ("as", "unknown", "as") {
        return Some((ESCAPE, "as unknown as"));
    }
    // Text between two tags has words beside it.
    let is_text = source.is_word(at + 1) && source.line(at + 1) == source.line(at);
    let is_type =
        BEFORE.contains(&before) && !matches!(next, ":" | "?" | "(" | "." | "<") && !is_text;
    (word == "any" && is_type).then_some((ESCAPE, "any"))
}

#[test]
fn ordinary_code_needs_no_tokens_but_every_suppression_still_does() {
    use Language::{Braces, Component, Go, Python, Rust, Script};
    for language in [Braces, Component, Go, Python, Rust, Script] {
        assert!(!may_silence(
            language,
            "price = amount * 2  // price in cents\n"
        ));
        for mark in ESCAPES.iter().chain(BLANKETS) {
            assert!(may_silence(language, &format!("x  // {mark}\n")), "{mark}");
        }
    }
    for language in [Script, Component] {
        assert!(may_silence(language, "let x: any;"));
        assert!(may_silence(language, "x as /* note */ unknown\n as T"));
    }
    assert!(may_silence(Rust, "#[allow(warnings)]"));
    assert!(may_silence(Rust, "#[expect(clippy::all)]"));
}
