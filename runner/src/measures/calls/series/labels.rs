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
pub(super) fn source(code: &Code<'_>, first: u32, last: u32) -> (u32, u32) {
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

/// Only unwrap a single literal argument. Computed entries have no visible size.
pub(super) fn entries(code: &Code<'_>, at: u32) -> Option<u32> {
    let open = match (code.file.language, code.text(at)) {
        (super::SourceLanguage::Python, "dict") => at + 1,
        (
            super::SourceLanguage::TypeScript
            | super::SourceLanguage::Script
            | super::SourceLanguage::JavaScript,
            "Object",
        ) if code.text(at + 1) == "." && code.text(at + 2) == "fromEntries" => at + 3,
        _ => return None,
    };
    (code.text(open) == "("
        && matches!(code.text(open + 1), "[" | "(")
        && code.close(open + 1) + 1 == code.close(open))
    .then_some(open + 1)
}

pub(super) fn contents<'a>(
    code: &Code<'a>,
    names: &Bindings<'a>,
    owner: Option<u32>,
    mut at: u32,
    end: u32,
) -> Vec<Source<'a>> {
    let mut seen = HashSet::new();
    let mut values = Vec::new();
    while at < end {
        let next = separator(code, at, end, &[","]);
        let (first, limit) = if matches!(code.text(at), "(" | "[") && code.close(at) + 1 == next {
            let last = next - 1;
            (separator(code, at + 1, last, &[","]) + 1, last)
        } else {
            let key = separator(code, at, next, &["=>", ":", "="]);
            (if key == next { at } else { key + 1 }, next)
        };
        if first < limit {
            let (first, last) = source(code, first, limit - 1);
            let value = names.domain(code, owner, first, last);
            if !matches!(value, Source::Choice(_) | Source::Count(2))
                || seen.insert(code.text(first))
            {
                values.push(value);
            }
        } else if at != next {
            values.push(Source::Count(OPEN));
        }
        at = next + 1;
    }
    values
}

fn write(
    notes: &mut Notes<'_>,
    line: u32,
    values: &[Source<'_>],
    left: &mut u32,
) -> Result<(), Reason> {
    let Ok(length) = u32::try_from(values.len()) else {
        return Err(Reason::TooLarge);
    };
    *left = left.checked_sub(length).ok_or(Reason::WorkLimit)?;
    for item in values {
        let (ty, count) = match *item {
            Source::Choice(ty) => (Some(ty), OPEN),
            Source::Count(n) => (None, n),
            Source::Map(_)
            | Source::Module
            | Source::Macro
            | Source::Constructor
            | Source::Instrument => (None, OPEN),
        };
        notes.add(DOMAIN, line, ty, count)?;
    }
    Ok(())
}

pub(super) fn record(
    code: &Code<'_>,
    names: &Bindings<'_>,
    (owner, (form, open)): (Option<u32>, (Form, u32)),
    notes: &mut Notes<'_>,
    left: &mut u32,
) -> Result<(), Reason> {
    let mut end = code.close(open);
    let mut at = open + 1;
    let line = code.line(open - u32::from(form == Form::Macro) - 1);
    notes.add(SITE, line, None, 0)?;
    if form == Form::Macro {
        at = separator(code, at, end, &[","]) + 1;
    }
    if form == Form::Unlabeled || at >= end {
        return Ok(());
    }
    if matches!(code.text(at), "&" | "**") {
        at += 1;
    }
    if let Some(Source::Map(id)) = names.get(owner, code.text(at))
        && (at + 1 == end || code.text(at + 1) == ",")
    {
        let group = names.maps.get(&id).ok_or(Reason::PartUnread)?;
        return write(notes, line, group, left);
    }
    if let Some(list) = entries(code, at) {
        end = code.close(list);
        at = list + 1;
    } else if matches!(code.text(at), "{" | "[") {
        end = code.close(at);
        at += 1;
    } else if form == Form::Object && code.text(at + 1) == "." && code.text(at + 3) == "{" {
        end = code.close(at + 3);
        at += 4;
    } else if matches!(form, Form::Slice | Form::Object) {
        return notes.add(DOMAIN, line, None, OPEN);
    }
    write(notes, line, &contents(code, names, owner, at, end), left)
}
