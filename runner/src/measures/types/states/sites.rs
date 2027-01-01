//! Retain only field labels and finite values. Never copy a literal payload.
use crate::engine::{Notes, answer::Reason, facts::SourceLanguage};
use crate::measures::marks::code::Code;
pub(super) const SITE: u16 = 8;

fn path(code: &Code<'_>, last: u32) -> (u32, String) {
    let mut first = last;
    while first >= 2 && matches!(code.text(first - 1), "." | "::") && code.is_name(first - 2) {
        first -= 2;
    }
    let parts: Vec<_> = (first..=last).step_by(2).map(|i| code.text(i)).collect();
    (first, parts.join("."))
}

fn site(code: &Code<'_>, at: u32, owner: Option<u32>) -> Option<(String, u32)> {
    use SourceLanguage::{Go, JavaScript, Python, Rust, Script, TypeScript};
    if !code.is_name(at) && code.text(at) != "Self" {
        return None;
    }
    let next = code.text(at + 1);
    let lang = code.file.language;
    let (symbol, step) = match lang {
        Rust | Go => ("{", 1),
        Python => ("(", 1),
        TypeScript | Script => ("=", 2),
        JavaScript => return None,
    };
    if next != symbol {
        return None;
    }
    let (first, mut name) = path(code, at);
    let before = if first > 0 { code.text(first - 1) } else { "" };
    let skip = match lang {
        Rust => matches!(
            before,
            "struct" | "enum" | "impl" | "trait" | "mod" | "->" | "for" | "union" | "use"
        ),
        Go => before == ")",
        Python => matches!(before, "def" | "class"),
        TypeScript | Script | JavaScript => before != ":",
    };
    if skip {
        return None;
    }
    if lang == Rust && name == "Self" {
        let tree = &code.file.tree;
        let item = tree.functions.get(owner? as usize)?.owner?;
        code.text(tree.items.get(item as usize)?.name)
            .clone_into(&mut name);
    }
    Some((name, at + step))
}

fn value(code: &Code<'_>, first: u32, end: u32, into: &mut String) {
    let name = code.text(first);
    if end == first + 1
        && (code.is_name(first)
            || matches!(
                name,
                "true" | "false" | "True" | "False" | "None" | "nil" | "null" | "undefined"
            ))
    {
        into.push_str(name);
    } else if end == first + 3
        && code.is_name(first)
        && matches!(code.text(first + 1), "." | "::")
        && code.is_name(first + 2)
    {
        into.push_str(name);
        into.push('.');
        into.push_str(code.text(first + 2));
    } else if name == "Some" && code.text(first + 1) == "(" && code.close(first + 1) + 1 == end {
        into.push('+');
    } else {
        into.push('?');
    }
}

fn fields(code: &Code<'_>, open: u32, into: &mut String) {
    if !matches!(code.text(open), "{" | "(") {
        return;
    }
    let close = code.close(open);
    let mut first = open + 1;
    while first < close {
        into.push(' ');
        if code.is_name(first) && matches!(code.text(first + 1), ":" | "=") {
            into.push_str(code.text(first));
            into.push('=');
            first += 2;
        }
        let mut end = first;
        while end < close && code.text(end) != "," {
            end = code.close(end) + 1;
        }
        value(code, first, end, into);
        first = end + 1;
    }
}

pub(in crate::measures::types) fn notes(
    code: &Code<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    for (at, owner) in code.tokens_with_owner() {
        if let Some((mut text, open)) = site(code, at, owner)
            && !code.is_test(at)
        {
            fields(code, open, &mut text);
            notes.add(SITE, code.line(at), Some(&text), 0)?;
        }
    }
    Ok(())
}
