//! Inline names and calls shown in examples. Text inside a code block is data only.

use crate::engine::answer::LineRange;
use crate::formats::Document;
use crate::markdown;

/// An identifier, possibly qualified, optionally followed by arguments.
pub(super) fn call(span: &str) -> Option<(&str, Option<&str>)> {
    let span = span.trim().trim_end_matches(';');
    let path = match span.split_once('(') {
        Some((path, args)) if args.ends_with(')') => path.trim_end(),
        Some(_) => return None,
        None => span,
    };
    let pair = path.rsplit_once("::").or_else(|| path.rsplit_once('.'));
    let (name, module) = match pair {
        Some((prefix, name)) => (name, prefix.rsplit([':', '.']).next()),
        None => (path, None),
    };
    let valid =
        |word: &str| !word.is_empty() && word.chars().all(|c| c == '_' || c.is_alphanumeric());
    (valid(name) && module.is_none_or(valid)).then_some((name, module))
}

/// A mention can describe the old API, a field of an input file or a local definition.
fn current(text: &str) -> bool {
    let lower = text.to_lowercase();
    let other = [
        "renamed from ",
        "removed ",
        "formerly ",
        "used to ",
        "no longer ",
        "pseudocode",
        "local function named ",
        "field named ",
        "column named ",
        "column label",
        "literal string",
    ];
    let migration = (lower.contains("replace ") && lower.contains(" with "))
        || (lower.contains("renamed ") && lower.contains(" to "));
    !(migration || other.iter().any(|part| lower.contains(part)))
}

pub(super) fn in_doc(doc: &Document) -> impl Iterator<Item = (LineRange, String)> + '_ {
    let headings = doc
        .headings
        .iter()
        .map(|h| (h.text.as_str(), LineRange::one(h.line)));
    let paragraphs = doc.paragraphs.iter().map(|p| (p.text.as_str(), p.lines));
    let inline = headings
        .chain(paragraphs)
        .filter(|(text, _)| current(text))
        .flat_map(|(text, lines)| {
            markdown::code_spans(text)
                .into_iter()
                .map(move |span| (lines, span))
        });
    let code = doc.code.iter().filter(|block| {
        matches!(
            block.language.as_deref(),
            Some(
                "python" | "py" | "rust" | "rs" | "go" | "ts" | "typescript" | "js" | "javascript"
            )
        )
    });
    let calls = code.flat_map(|block| {
        (block.lines.first..)
            .zip(block.text.lines())
            .filter(|(_, text)| text.contains('('))
            .map(|(line, text)| (LineRange::one(line), text.trim().to_owned()))
    });
    inline.chain(calls)
}
