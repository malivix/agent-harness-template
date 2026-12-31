//! Split only at the separators of this call or label object.
use super::bindings::{Form, Source};
use super::{Bindings, Code, DOMAIN, HashSet, Notes, OPEN, Reason, SITE};

fn separator(code: &Code<'_>, mut at: u32, end: u32, stop: &[&str]) -> u32 {
    while at < end && !stop.contains(&code.text(at)) {
        at = code.close(at) + 1;
    }
    at.min(end)
}

/// Retain the identity of the input across a simple string conversion.
fn source(code: &Code<'_>, first: u32, last: u32) -> (u32, u32) {
    let inner = match (code.file.language, code.text(first)) {
        (super::SourceLanguage::Rust, "format")
            if last == first + 6
                && code.text(first + 1) == "!"
                && matches!(code.text(first + 3), r#""{:?}""# | r#""{}""#)
                && code.text(first + 4) == "," =>
        {
            first + 5
        }
        (super::SourceLanguage::Go, "string")
            if last == first + 3 && code.text(first + 1) == "(" =>
        {
            first + 2
        }
        _ => return (first, last),
    };
    if code.is_name(inner) && code.text(last) == ")" {
        (inner, inner)
    } else {
        (first, last)
    }
}

pub(super) fn record(
    code: &Code<'_>,
    names: &Bindings<'_>,
    owner: Option<u32>,
    (form, open): (Form, u32),
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    let mut end = code.close(open);
    let mut at = open + 1;
    if form == Form::Macro {
        at = separator(code, at, end, &[","]) + 1;
    }
    if matches!(form, Form::Object | Form::Slice) || code.text(at) == "{" {
        let delimiter = if form == Form::Slice { "[" } else { "{" };
        let start = at;
        while at < end && code.text(at) != delimiter {
            at = code.close(at) + 1;
        }
        if at >= end {
            if start < end {
                notes.add(SITE, code.line(open - 1), None, 0)?;
                notes.add(DOMAIN, code.line(open - 1), None, OPEN)?;
            }
            return Ok(());
        }
        end = code.close(at);
        at += 1;
    }
    let line = code.line(open - u32::from(form == Form::Macro) - 1);
    if form == Form::Unlabeled || at >= end {
        return notes.add(SITE, line, None, 0);
    }
    notes.add(SITE, line, None, 0)?;
    let mut seen = HashSet::new();
    while at < end {
        let next = separator(code, at, end, &[","]);
        let key = separator(code, at, next, &["=>", ":", "="]);
        let first = if key == next { at } else { key + 1 };
        if first < next {
            let (first, last) = source(code, first, next - 1);
            let source = names.domain(code, owner, first, last);
            let name = code.text(first);
            if !matches!(source, Source::Choice(_) | Source::Count(2)) || seen.insert(name) {
                let (ty, count) = match source {
                    Source::Choice(ty) => (Some(ty), OPEN),
                    Source::Count(n) => (None, n),
                    Source::Constructor | Source::Module | Source::Instrument | Source::Macro => {
                        (None, OPEN)
                    }
                };
                notes.add(DOMAIN, line, ty, count)?;
            }
        }
        at = next + 1;
    }
    Ok(())
}
