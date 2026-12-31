//! Keep each list separate, even when two share a line.
use super::syntax::{PATTERN, value};
use crate::engine::{
    Notes,
    answer::Reason,
    facts::{SourceLanguage, TokenKind},
};
use crate::measures::marks::code::Code;

pub(super) const LIST: u16 = 10;
pub(super) const COMPUTED: u16 = 11;

fn sql(text: &str, line: u32, notes: &mut Notes<'_>) -> Result<(), Reason> {
    let Some(first) = text.split_whitespace().next() else {
        return Ok(());
    };
    if ![
        "select", "create", "delete", "update", "check", "where", "and", "alter",
    ]
    .iter()
    .any(|token| first.eq_ignore_ascii_case(token))
    {
        return Ok(());
    }
    let Ok(groups) = crate::formats::membership(text) else {
        return notes.add(COMPUTED, line, None, 0);
    };
    for group in groups {
        notes.add(LIST, line, None, 0)?;
        for word in group {
            notes.add(PATTERN, line, Some(&word), 0)?;
        }
    }
    Ok(())
}

fn elements(code: &Code<'_>, at: u32) -> Vec<u32> {
    let end = code.close(at);
    let mut next = at + 1;
    let mut words = Vec::new();
    let mut separator = false;
    while next < end {
        if code.kind(next) == TokenKind::LineEnd {
            next += 1;
            continue;
        }
        if separator {
            if code.text(next) != "," {
                return Vec::new();
            }
        } else {
            while code.is_name(next) && matches!(code.text(next + 1), "." | "::") {
                next += 2;
            }
            if !matches!(
                code.kind(next),
                TokenKind::Text | TokenKind::Number | TokenKind::Name
            ) {
                return Vec::new();
            }
            words.push(next);
        }
        separator = !separator;
        next += 1;
    }
    words
}

pub(in crate::measures::cases) fn read(
    code: &Code<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    for at in 0..code.len() {
        if code.kind(at) == TokenKind::Text {
            if !code.is_test(at) {
                sql(value(code, at), code.line(at), notes)?;
            }
            continue;
        }
        let list = match code.text(at) {
            "[" => true,
            "(" => {
                code.file.language == SourceLanguage::Python && !code.is_name(at.saturating_sub(1))
            }
            "{" => matches!(
                code.file.language,
                SourceLanguage::Python | SourceLanguage::Go
            ),
            _ => false,
        };
        if !list || code.is_test(at) {
            continue;
        }
        let words = elements(code, at);
        if words.len() < 2 {
            continue;
        }
        notes.add(LIST, code.line(at), None, 0)?;
        for word in words {
            notes.add(PATTERN, code.line(word), Some(value(code, word)), 0)?;
        }
    }
    Ok(())
}
