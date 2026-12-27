//! The rows `type-escapes` and `suppressed-warnings`: what turns a check off and gives no reason.
//!
//! The lists of comments are those of the older check, so both say the same.

use std::collections::HashSet;

use super::code::Code;
use super::remark::{Remark, has_words};
use super::{ESCAPE, Mark, SILENCE};
use crate::checks::change_view::escapes::{BLANKETS, ESCAPES};
use crate::engine::facts::{
    FunctionFlags, Keyword, MemberKind, Operator, SourceLanguage, TokenSpan,
};

/// The fewest words of a reason.
const REASON: usize = 3;

/// How far back the bracket of an import is looked for.
const IMPORT: u32 = 256;

pub(super) fn find(code: &Code<'_>, remarks: &[Remark<'_>], marks: &mut Vec<Mark>) {
    let language = code.file.language;
    let mut found = Vec::new();
    let mut reasons = Vec::new();
    let split = if language == SourceLanguage::Python {
        " #"
    } else {
        " //"
    };
    for remark in remarks.iter().filter(|remark| !remark.is_doc) {
        for piece in remark.text.split(split) {
            let text =
                piece.trim_matches(|sign: char| sign.is_whitespace() || "/*#".contains(sign));
            match directive(text) {
                Directive::Silent(row) => found.push(Mark::new(row, remark.line, text)),
                Directive::None => {
                    // The last line of a long reason can be short.
                    let goes_on = remark.is_alone
                        && remark.line > 1
                        && reasons.last() == Some(&(remark.line - 1, true));
                    if has_words(text, if goes_on { 1 } else { REASON }) {
                        reasons.push((remark.line, remark.is_alone));
                    }
                }
                Directive::Named => {}
            }
        }
    }
    let is_explained = |line: u32| {
        // In Go the comment above documents the item.
        let above =
            language != SourceLanguage::Go && reasons.binary_search(&(line - 1, true)).is_ok();
        above || reasons.binary_search_by_key(&line, |(at, _)| *at).is_ok()
    };
    match language {
        SourceLanguage::Rust => rust(code, &is_explained, &mut found),
        SourceLanguage::Python => python(code, &mut found),
        SourceLanguage::Go => go(code, &mut found),
        SourceLanguage::TypeScript | SourceLanguage::Script => script(code, &mut found),
        SourceLanguage::JavaScript => {}
    }
    marks.extend(found.into_iter().filter(|mark| !is_explained(mark.line)));
}

/// What a comment tells a tool.
enum Directive {
    /// Nothing.
    None,
    /// It turns something off and names a rule or a reason.
    Named,
    /// It turns something off, for the row with this number.
    Silent(u16),
}

fn directive(text: &str) -> Directive {
    let after = |marks: &[&str]| {
        let mut rests = marks.iter().filter_map(|mark| text.strip_prefix(mark));
        rests.find(|rest| !rest.starts_with(|sign: char| sign.is_alphanumeric() || sign == '-'))
    };
    if let Some(rest) = after(ESCAPES) {
        let is_named = rest.starts_with('[') || has_words(rest, REASON);
        return if is_named {
            Directive::Named
        } else {
            Directive::Silent(ESCAPE)
        };
    }
    let Some(rest) = after(BLANKETS) else {
        return Directive::None;
    };
    let (names, reason) = rest.split_once("--").unwrap_or((rest, ""));
    let names = names.trim_matches([' ', ':', '=']);
    let is_blanket = matches!(names, "" | "all") && !has_words(reason, REASON);
    if is_blanket {
        Directive::Silent(SILENCE)
    } else {
        Directive::Named
    }
}

/// `#[allow(warnings)]` and `#[allow(clippy::all)]`, and calls that skip a check of the compiler.
fn rust(code: &Code<'_>, is_explained: &dyn Fn(u32) -> bool, found: &mut Vec<Mark>) {
    // The end of the last unsafe block with a reason, which counts for all calls in it.
    let mut safe = 0;
    for token in 0..code.len() {
        if code.is_word(token, Keyword::Unsafe) && is_explained(code.line(token)) {
            safe = safe.max(code.mate(token + 1).unwrap_or_default());
        }
        if !code.is_name(token) {
            continue;
        }
        let (text, before) = (code.text(token), code.text(token.wrapping_sub(1)));
        if matches!(text, "allow" | "expect") && matches!(before, "[" | ",") {
            let Some(end) = code.mate(token + 1) else {
                continue;
            };
            let has = |word| (token..end).any(|at| code.text(at) == word);
            let is_all =
                |at: u32| code.text(at) == "all" && code.text(at.wrapping_sub(2)) == "clippy";
            let what = if has("warnings") {
                "allow(warnings)"
            } else if (token..end).any(is_all) {
                "allow(clippy::all)"
            } else {
                continue;
            };
            if !has("reason") {
                found.push(Mark::new(SILENCE, code.line(token), what));
            }
        } else if (text == "transmute" || text.ends_with("_unchecked"))
            && before != "fn"
            && matches!(code.text(token + 1), "(" | "::")
            && token > safe
            && !code.is_test(token)
        {
            found.push(Mark::new(ESCAPE, code.line(token), text));
        }
    }
}

/// `cast(...)` of the module `typing`, and `Any` as a whole type.
fn python(code: &Code<'_>, found: &mut Vec<Mark>) {
    let tree = code.file.tree;
    // Other modules have a `cast` too.
    let (mut modules, mut casts, mut anys) = (HashSet::new(), HashSet::new(), HashSet::new());
    for import in &tree.imports {
        let &[path] = import.path.of(&tree.segments) else {
            continue;
        };
        if !matches!(code.text(path), "typing" | "typing_extensions") {
            continue;
        }
        let names = import.names.of(&tree.import_names);
        if names.is_empty() {
            modules.insert(code.text(import.here.unwrap_or(path)));
        }
        for name in names {
            let here = code.text(name.here.unwrap_or(name.name));
            match code.text(name.name) {
                "cast" => casts.insert(here),
                "Any" => anys.insert(here),
                _ => false,
            };
        }
    }
    for token in 0..code.len() {
        let text = code.text(token);
        let is_member = matches!(text, "cast" | "Any")
            && code.text(token.wrapping_sub(1)) == "."
            && modules.contains(code.text(token.wrapping_sub(2)));
        let first = if is_member { token - 2 } else { token };
        let before = code.text(first.wrapping_sub(1));
        let is_cast = (is_member && text == "cast" || casts.contains(text))
            && code.is(token + 1, Operator::ParenOpen)
            && !matches!(before, "." | "def");
        // `**options: Any` takes what belongs to somebody else.
        let is_rest = || matches!(code.text(first.wrapping_sub(3)), "*" | "**");
        let is_whole = || matches!(code.text(token + 1).trim(), "" | "," | ")" | "=" | ":");
        let is_any = (is_member && text == "Any" || anys.contains(text))
            && matches!(before, ":" | "->")
            && is_whole()
            && !is_rest();
        if (is_cast || is_any) && !code.is_test(token) {
            let what = if is_cast { "cast" } else { "Any" };
            found.push(Mark::new(ESCAPE, code.line(token), what));
        }
    }
}

/// `any` in the type of a parameter that other packages see, and in the type of a field.
fn go(code: &Code<'_>, found: &mut Vec<Mark>) {
    let tree = code.file.tree;
    let mut check = |name: Option<u32>, written: Option<TokenSpan>| {
        let Some(TokenSpan { first, last }) = written else {
            return;
        };
        // `args ...any` takes what a text is made of.
        let is_any = |at: u32| {
            code.text(at) == "any" && code.text(at.wrapping_sub(1)) != "..."
                || code.text(at) == "interface" && code.mate(at + 1) == Some(at + 2)
        };
        if (first..=last).any(is_any) && !code.is_test(first) {
            // `a, b any` are two names with the type of `a any` and `b any`.
            let name = name.map_or("", |name| code.text(name));
            let quoted = code.quote(first, last + 1);
            let text = format!("{name} {quoted}");
            found.push(Mark::new(ESCAPE, code.line(first), text.trim_start()));
        }
    };
    let functions = tree.functions.iter();
    for own in functions.filter(|own| own.flags.has(FunctionFlags::PUBLIC)) {
        for parameter in own.parameters.of(&tree.parameters) {
            check(parameter.name, parameter.written);
        }
    }
    for own in tree
        .members
        .iter()
        .filter(|own| own.kind == MemberKind::Field)
    {
        check(Some(own.name), own.written);
    }
}

/// The type `any`, and `as unknown as`.
fn script(code: &Code<'_>, found: &mut Vec<Mark>) {
    #[rustfmt::skip]
    const BEFORE: &[&str] = &["as", "<", ">", ":", "|", "&", ",", "=", "["];
    if code.file.file.class == crate::engine::facts::PathClass::Test {
        return;
    }
    let is_value = (0..code.len()).any(|token| names_any(code, token));
    for token in 0..code.len() {
        let (before, text) = (code.text(token.wrapping_sub(1)), code.text(token));
        let next = code.text(token + 1);
        if (before, text, next) == ("as", "unknown", "as") {
            found.push(Mark::new(ESCAPE, code.line(token), "as unknown as"));
        } else if !is_value
            && text == "any"
            && BEFORE.contains(&before)
            // A key, a method and a call can have the name too.
            && !matches!(next, ":" | "?" | "(" | "." | "<")
        {
            found.push(Mark::new(ESCAPE, code.line(token), text));
        }
    }
}

/// `const any = ...`, `(any) => ...`, `import { any }`: in this file `any` is a value.
fn names_any(code: &Code<'_>, token: u32) -> bool {
    if code.text(token) != "any" {
        return false;
    }
    let (before, next) = (code.text(token.wrapping_sub(1)), code.text(token + 1));
    let is_imported = || {
        let mut near = (token.saturating_sub(IMPORT)..token).rev();
        let open = near.find(|&open| code.is(open, Operator::BraceOpen));
        let end = open.and_then(|open| code.mate(open));
        end.is_some_and(|end| end > token && code.text(end + 1) == "from")
    };
    matches!(before, "const" | "let" | "var" | "function" | "import")
        || (matches!(before, "," | "as") && matches!(next, "," | "}") && is_imported())
        || (before == "{" && matches!(next, "," | "}"))
        || (before == "(" && matches!(next, "," | ")" | ":" | "=") && code.text(token + 2) != "[")
}
