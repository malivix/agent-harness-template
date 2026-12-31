//! Only names from known positions in instrumentation calls.
use super::{EVENT, FileText, METRIC, Notes, Reason, SPAN};
use crate::engine::facts::{PathClass, SourceLanguage, TokenKind};
use crate::measures::marks::code::Code;

fn family(name: &str, owner: &str) -> Option<u16> {
    match name {
        "counter" | "gauge" | "histogram" | "summary" | "countervec" | "gaugevec"
        | "histogramvec" | "newcounter" | "newgauge" | "newhistogram" | "newsummary"
        | "newcountervec" | "newgaugevec" | "newhistogramvec" | "newsummaryvec"
        | "createcounter" | "createhistogram" | "creategauge" | "registercounter"
        | "registergauge" | "registerhistogram" | "int64counter" | "float64histogram"
        | "create_counter" | "create_gauge" | "create_histogram" => Some(METRIC),
        "inc" | "increment" | "count" | "timing" | "observe"
            if matches!(owner, "stats" | "statsd" | "metrics" | "meter") =>
        {
            Some(METRIC)
        }
        "startspan"
        | "start_span"
        | "start_as_current_span"
        | "span"
        | "info_span"
        | "debug_span"
        | "trace_span"
        | "warn_span"
        | "error_span" => Some(SPAN),
        "start" if owner.contains("tracer") => Some(SPAN),
        "event" | "log_event" | "logevent" | "addevent" | "add_event" => Some(EVENT),
        "info" | "warn" | "warning" | "debug" | "error" | "critical" | "trace"
            if owner.contains("log") || matches!(owner, "tracing" | "zap") =>
        {
            Some(EVENT)
        }
        _ => None,
    }
}

// Only compact literal identifiers are keys. In particular a formatted log
// message or a second argument with a payload must never appear in a report.
fn literal<'a>(code: &Code<'a>, at: u32) -> Option<&'a str> {
    if code.kind(at) != TokenKind::Text || matches!(code.text(at + 1), "+" | "." | "%" | "*") {
        return None;
    }
    let text = code.text(at);
    let quote = text.chars().next()?;
    if !matches!(quote, '\'' | '"' | '`') {
        return None;
    }
    let key = text.strip_prefix(quote)?.strip_suffix(quote)?;
    (key.len() <= 256
        && key.starts_with(|ch: char| ch.is_ascii_alphabetic() || ch == '_')
        && key
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:/-".contains(&c)))
    .then_some(key)
}

fn argument(code: &Code<'_>, open: u32, kind: u16) -> u32 {
    let start = open + 1;
    let end = code.close(open).min(start + 64);
    if kind == METRIC || kind == EVENT || code.text(start) == "{" {
        for i in start..end {
            if matches!(
                code.text(i),
                "Name" | "name" | "event" | "event_name" | "\"name\"" | "'name'"
            ) && matches!(code.text(i + 1), ":" | "=")
            {
                return i + 2;
            }
            if code.kind(i) == TokenKind::Text || matches!(code.text(i), ";" | "}") {
                break;
            }
        }
    }
    let prior = code.text(open.wrapping_sub(1));
    if (kind == SPAN && matches!(prior, "Start" | "!")) || (kind == EVENT && prior == "!") {
        for i in start..end {
            if code.kind(i) == TokenKind::Text {
                return i;
            }
        }
    }
    start
}
pub(in crate::measures::settings) fn note(
    file: &FileText<'_>,
    notes: &mut Notes<'_>,
) -> Result<(), Reason> {
    if file.file.class != PathClass::Product {
        return Ok(());
    }
    let code = Code::new(file);
    let locals = file
        .tree
        .items
        .iter()
        .filter(|item| code.text(item.name + 1) == "(")
        .map(|item| item.name)
        .map(|name| code.text(name))
        .collect::<std::collections::HashSet<_>>();
    for i in 0..code.len() {
        if !code.is_name(i) || code.is_test(i) {
            continue;
        }
        let open = i + 1 + u32::from(code.text(i + 1) == "!");
        if code.text(open) != "("
            || matches!(
                code.text(i.wrapping_sub(1)),
                "func" | "def" | "function" | "fn"
            )
        {
            continue;
        }
        if !matches!(code.text(i.wrapping_sub(1)), "." | "::") && locals.contains(code.text(i)) {
            continue;
        }
        let name = code.text(i).to_ascii_lowercase();
        let receiver = i.wrapping_sub(2);
        // A tracer may be constructed inline, as in Tracer(...).Start(...).
        let object = if code.text(receiver) == ")" {
            code.mate(receiver)
                .and_then(|at| at.checked_sub(1))
                .unwrap_or(receiver)
        } else {
            receiver
        };
        let owner = code.text(object).to_ascii_lowercase();
        let Some(kind) = family(&name, &owner) else {
            continue;
        };
        let at = argument(&code, open, kind);
        let key = literal(&code, at);
        if key.is_none() && kind == EVENT && code.kind(at) == TokenKind::Text {
            continue;
        }
        notes.add(kind, code.line(i), key, 0)?;
        if let Some(key) = key
            && kind == METRIC
        {
            if name.contains("histogram") {
                for suffix in ["_count", "_sum", "_bucket"] {
                    notes.add(kind, code.line(i), Some(&format!("{key}{suffix}")), 0)?;
                }
            }
            if name == "counter"
                && file.language == SourceLanguage::Python
                && !key.ends_with("_total")
            {
                notes.add(kind, code.line(i), Some(&format!("{key}_total")), 0)?;
            }
        }
    }
    Ok(())
}
