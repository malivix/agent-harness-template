//! Read the complete debug diagnostics of a frozen cargo-deny licenses check.
//! Only the generated package identifiers and version are used here. The caller
//! supplies each expression from the already matched local package record.
use crate::engine::answer::Reason;
use serde_json::{Value, json};
use std::collections::BTreeMap;

mod adapter;
mod export;
pub(in crate::adapters) use adapter::ADAPTER;
#[cfg(test)]
use export::parse;
const BAD: Reason = Reason::UnknownForm;

fn string<'a>(object: &'a Value, key: &str) -> Result<&'a str, Reason> {
    object.get(key).and_then(Value::as_str).ok_or(BAD)
}

fn list<'a>(object: &'a Value, key: &str) -> Result<&'a [Value], Reason> {
    object
        .get(key)
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or(BAD)
}

fn decision<'a>(
    fields: &'a Value,
    expected: &BTreeMap<String, String>,
) -> Result<(&'a str, bool), Reason> {
    let allowed = match (string(fields, "code")?, string(fields, "severity")?) {
        ("accepted", "help") => true,
        ("rejected", "error") => false,
        _ => return Err(BAD),
    };
    let [graph] = list(fields, "graphs")? else {
        return Err(BAD);
    };
    let package = graph.get("Krate").ok_or(BAD)?;
    let id = string(package, "name")?;
    let expression = expected.get(id).ok_or(BAD)?;
    if string(package, "version")? != "1.0.0" {
        return Err(BAD);
    }
    let [first, reasons @ ..] = list(fields, "labels")? else {
        return Err(BAD);
    };
    if !string(first, "message")?.is_empty() || string(first, "span")? != expression {
        return Err(BAD);
    }
    check_labels(expression, reasons, string(fields, "code")?)?;
    Ok((id, allowed))
}

// Bound the input before matching the tool labels. This check recognizes
// neither license policy nor precedence. Only the tool supplies a decision.
fn bounded(expression: &str) -> bool {
    if expression.is_empty() || expression.len() > 4096 {
        return false;
    }
    let mut depth = 0_u8;
    for byte in expression.bytes() {
        match byte {
            b'(' if depth < 32 => depth += 1,
            b')' if depth > 0 => depth -= 1,
            b' ' | b'-' | b'.' => (),
            _ if byte.is_ascii_alphanumeric() => (),
            _ => return false,
        }
    }
    depth == 0
}

fn identifier(term: &str) -> bool {
    !term.starts_with("LicenseRef-")
        && !term.starts_with("DocumentRef-")
        && !matches!(term, "" | "WITH" | "AND" | "OR")
        && term
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.'))
}

// Check the tool's conclusion against its own operand diagnostics. Only
// cargo-deny can name an accepted operand. An inconsistent report is a gap.
fn check_labels(expression: &str, labels: &[Value], decision: &str) -> Result<(), Reason> {
    if !bounded(expression) {
        return Err(BAD);
    }
    let mut operands = labels.iter();
    let mut text = expression;
    let permits = group(&mut text, &mut operands)?;
    if !text.trim().is_empty() || operands.next().is_some() || permits != (decision == "accepted") {
        return Err(BAD);
    }
    Ok(())
}

// The input has at most 32 nested groups. Each label is consumed once.
fn group(text: &mut &str, labels: &mut std::slice::Iter<'_, Value>) -> Result<bool, Reason> {
    let mut alternative = false;
    let mut conjunction = true;
    loop {
        *text = text.trim_start();
        let value = if let Some(inner) = text.strip_prefix('(') {
            *text = inner;
            let nested = group(text, labels)?;
            *text = text.strip_prefix(')').ok_or(BAD)?;
            nested
        } else {
            let label = labels.next().ok_or(BAD)?;
            let term = string(label, "span")?;
            if !identifier(term) {
                return Err(BAD);
            }
            *text = text.strip_prefix(term).ok_or(BAD)?;
            match string(label, "message")? {
                "accepted: license is explicitly allowed" => true,
                "rejected: license is not explicitly allowed" => false,
                _ => return Err(BAD),
            }
        };
        conjunction &= value;
        let next = text.trim_start();
        if next.is_empty() || next.starts_with(')') {
            *text = next;
            return Ok(alternative || conjunction);
        }
        if !text.starts_with(' ') {
            return Err(BAD);
        }
        if let Some(rest) = next.strip_prefix("AND ") {
            *text = rest;
        } else if let Some(rest) = next.strip_prefix("OR ") {
            *text = rest;
            alternative |= conjunction;
            conjunction = true;
        } else {
            return Err(BAD);
        }
    }
}

fn unused(fields: &Value) -> Result<(), Reason> {
    let [label] = list(fields, "labels")? else {
        return Err(BAD);
    };
    if !list(fields, "graphs")?.is_empty()
        || string(fields, "severity")? != "warning"
        || string(label, "message")? != "unmatched license allowance"
        || string(label, "span")?.is_empty()
    {
        return Err(BAD);
    }
    Ok(())
}

fn decisions(
    events: &[Value],
    code: i32,
    expected: &BTreeMap<String, String>,
) -> Result<BTreeMap<String, bool>, Reason> {
    let Some((summary, diagnostics)) = events.split_last() else {
        return Err(BAD);
    };
    let mut decisions = BTreeMap::new();
    let mut errors = 0_usize;
    let mut warnings = 0_usize;
    for event in diagnostics {
        if string(event, "type")? != "diagnostic" {
            return Err(BAD);
        }
        let fields = event.get("fields").ok_or(BAD)?;
        if string(fields, "code")? == "license-not-encountered" {
            unused(fields)?;
            warnings += 1;
            continue;
        }
        let (id, allowed) = decision(fields, expected)?;
        if decisions.insert(id.to_owned(), allowed).is_some() {
            return Err(BAD);
        }
        errors += usize::from(!allowed);
    }
    if decisions.is_empty()
        || decisions.len() != expected.len()
        || code != if errors == 0 { 0 } else { 4 }
    {
        return Err(BAD);
    }
    let counts = json!({"licenses":{"errors":errors,"helps":decisions.len()-errors,"warnings":warnings,"notes":0}});
    if string(summary, "type")? != "summary" || summary.get("fields") != Some(&counts) {
        return Err(BAD);
    }
    Ok(decisions)
}
#[cfg(test)]
mod tests;
