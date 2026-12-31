//! Record exact equality privately. A table counts as one convention.
use super::{FileText, Notes, Reason};
use crate::engine::facts::TokenKind;
use crate::measures::marks::code::Code;
use std::fmt::Write as _;

pub(super) const NUMBER: u16 = 63;
pub(super) const TEXT: u16 = 64;
pub(super) const FORMAT: u16 = 65;
pub(super) const TABLE: u16 = 66;
pub(super) const ORDER: u16 = 67;

fn content(s: &str) -> &str {
    for mark in ['"', '\'', '`'] {
        if let Some(inner) = s.strip_prefix(mark).and_then(|v| v.strip_suffix(mark)) {
            return inner;
        }
    }
    s
}
fn format_string(s: &str) -> bool {
    s.split_once('{')
        .is_some_and(|(_, tail)| tail.contains('}'))
        || s.as_bytes()
            .windows(2)
            .any(|p| p[0] == b'%' && p[1].is_ascii_alphabetic())
}

// Stop at the first nested expression. A token can only belong to one flat table.
fn table(code: &Code<'_>, start: u32) -> Option<String> {
    let mut key = String::new();
    let mut values = 0;
    let mut comma = false;
    for i in start + 1..code.close(start) {
        let s = code.text(i);
        if matches!(code.kind(i), TokenKind::Text | TokenKind::Number) {
            let text = code.kind(i) == TokenKind::Text;
            let v = if text { content(s) } else { s };
            let tag = if text { 's' } else { 'n' };
            write!(key, "{tag}{}:{v}", v.len()).ok()?;
            values += 1;
        } else if matches!(s, "," | ":" | "-") {
            comma |= s == "," && values > 0;
            key.push_str(s);
        } else if code.kind(i) != TokenKind::LineEnd {
            return None;
        }
    }
    if key.ends_with(',') {
        key.pop();
    }
    (values >= 2 && comma).then_some(key)
}

// Keep the fixed pieces, ignoring the expressions between them.
fn template(code: &Code<'_>, start: u32, omit: &mut [bool]) -> Option<String> {
    let end = code.close(start);
    if end == start {
        return None;
    }
    let mut at = start;
    let mut key = String::new();
    let mut fixed = false;
    while at <= end {
        if code.text(at) == "{" {
            at = code.close(at) + 1;
            key.push_str("{}");
        } else {
            let part = code.text(at);
            fixed |= part.chars().any(char::is_alphanumeric);
            omit[at as usize] = true;
            write!(key, "{}:{part}", part.len()).ok()?;
            at += 1;
        }
    }
    fixed.then_some(key)
}

pub(in crate::measures::calls) fn note(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    let code = Code::new(file);
    let mut omit = vec![false; code.len() as usize];
    for import in &file.tree.imports {
        for &at in import.path.of(&file.tree.segments) {
            omit[at as usize] = true;
        }
    }
    for i in 0..code.len() {
        if code.kind(i) == TokenKind::TemplateStart
            && !code.is_test(i)
            && let Some(key) = template(&code, i, &mut omit)
        {
            notes.add(FORMAT, code.line(i), Some(&key), 1)?;
        }
        if matches!(code.text(i), "[" | "{")
            && !code.is_test(i)
            && let Some(key) = table(&code, i)
        {
            notes.add(TABLE, code.line(i), Some(&key), 0)?;
            omit[i as usize..code.close(i) as usize].fill(true);
        }
    }
    for literal in &file.tree.literals {
        let i = literal.token;
        if omit[i as usize] || code.is_test(i) {
            continue;
        }
        let s = code.text(i);
        if code.kind(i) == TokenKind::Number
            && !matches!(s, "0" | "1" | "100" | "0.0" | "1.0" | "100.0")
        {
            let negative = i > 0 && code.text(i - 1) == "-";
            notes.add(NUMBER, code.line(i), Some(s), i64::from(negative))?;
        } else if code.kind(i) == TokenKind::Text {
            let value = content(s);
            if value.trim().is_empty() {
                continue;
            }
            let kind = if format_string(value) { FORMAT } else { TEXT };
            notes.add(kind, code.line(i), Some(value), 0)?;
        }
    }
    for (row, call) in (0u32..).zip(&file.tree.calls) {
        let Some(&first) = call.callee.of(&file.tree.segments).first() else {
            continue;
        };
        if code.is_test(first) {
            continue;
        }
        let positional = call
            .arguments
            .of(&file.tree.arguments)
            .iter()
            .filter(|a| a.name.is_none() && !matches!(code.text(a.value.first), "*" | "**" | "..."))
            .take(3)
            .count();
        if positional == 3 {
            notes.add(ORDER, row, None, 0)?;
        }
    }
    Ok(())
}
