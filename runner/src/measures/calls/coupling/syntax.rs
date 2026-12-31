//! Write sites, conventional private fields and parameters used as branch conditions.
use super::{FileText, Notes, Reason};
use crate::engine::facts::{ItemKind, SourceLanguage};
use crate::measures::marks::code::Code;

pub(super) const WRITE: u16 = 68;
pub(super) const GLOBAL: u16 = 69;
pub(super) const PRIVATE: u16 = 70;
pub(super) const TESTED: u16 = 71;
pub(super) const CONSTRUCTED: u16 = 72;

fn write_operator(op: &str) -> bool {
    matches!(
        op,
        "=" | "+="
            | "-="
            | "*="
            | "/="
            | "%="
            | "&="
            | "|="
            | "^="
            | "<<="
            | ">>="
            | "++"
            | "--"
            | "??="
            | "||="
            | "&&="
            | "**="
            | "//="
    )
}

fn path(code: &Code<'_>, last: u32) -> Option<String> {
    if !code.is_name(last) {
        return None;
    }
    let mut start = last;
    while start >= 2 && matches!(code.text(start - 1), "." | "::") {
        if !code.is_name(start - 2) {
            return None;
        }
        start -= 2;
    }
    let mut key = String::new();
    for at in (start..=last).step_by(2) {
        if !key.is_empty() {
            key.push('.');
        }
        key.push_str(code.text(at));
    }
    Some(key)
}

fn declarations(code: &Code<'_>, notes: &mut Notes<'_>) -> Result<(), Reason> {
    for item in &code.file.tree.items {
        if item.is_local || item.owner.is_some() {
            continue;
        }
        let at = item.name;
        let name = code.text(at);
        let value = matches!(item.kind, ItemKind::Variable | ItemKind::Constant);
        if value {
            let mutable = match code.file.language {
                SourceLanguage::Rust => {
                    at >= 2 && code.text(at - 2) == "static" && code.text(at - 1) == "mut"
                }
                SourceLanguage::Python => true,
                SourceLanguage::Go
                | SourceLanguage::TypeScript
                | SourceLanguage::Script
                | SourceLanguage::JavaScript => item.kind == ItemKind::Variable,
            };
            if mutable {
                notes.add(GLOBAL, code.line(at), Some(name), 0)?;
            }
            if code.text(at + 1) == "=" {
                let target = at + 2 + u32::from(code.text(at + 2) == "new");
                if code.is_name(target) && matches!(code.text(target + 1), "(" | "{") {
                    let pair = format!("{name}.{}", code.text(target));
                    notes.add(CONSTRUCTED, code.line(at), Some(&pair), 0)?;
                }
            }
        }
        if item.kind == ItemKind::Type {
            for i in item.span.first..=item.span.last {
                let field = code.text(i);
                if field.starts_with('_') && code.is_name(i) {
                    let pair = format!("{name}.{field}");
                    notes.add(PRIVATE, code.line(i), Some(&pair), 0)?;
                }
            }
        }
    }
    Ok(())
}

pub(in crate::measures::calls) fn note(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    let code = Code::new(file);
    declarations(&code, notes)?;
    let mut functions = (0i64..).zip(&file.tree.functions).peekable();
    let mut stack = Vec::new();
    for i in 0..code.len() {
        while let Some(&(n, f)) = functions.peek()
            && f.span.first <= i
        {
            stack.push((f.span.last, n));
            functions.next();
        }
        while stack.last().is_some_and(|(last, _)| *last < i) {
            stack.pop();
        }
        if code.is_test(i) {
            continue;
        }
        let scope = stack.last().map_or(-1, |(_, n)| *n);
        if write_operator(code.text(i))
            && i > 0
            && let Some(key) = path(&code, i - 1)
            && (key.contains('.') || file.language == SourceLanguage::Rust)
        {
            notes.add(WRITE, code.line(i - 1), Some(&key), scope)?;
        }
        if matches!(code.text(i), "if" | "while" | "switch" | "match") && scope >= 0 {
            let mut k = i + 1;
            while matches!(code.text(k), "(" | "!" | "not") {
                k += 1;
            }
            if code.is_name(k) {
                notes.add(TESTED, code.line(k), Some(code.text(k)), scope)?;
            }
        }
    }
    Ok(())
}
