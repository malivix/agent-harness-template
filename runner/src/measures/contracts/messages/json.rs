//! Structural implication for the supported JSON Schema subset.
use super::super::changes::{Direction, scalar};
use super::{BTreeSet, Checked, Reason, Work};
use serde_json::{Map, Value};
use std::fmt::Write;

pub(super) fn parse(text: &str) -> Checked<Value> {
    let Ok(data) = serde_json::from_str::<Value>(text) else {
        return Err(Reason::UnknownForm);
    };
    // A JSON object has one unquoted colon per key. A map that lost a
    // duplicate key has fewer, even when the spelling used escapes.
    let mut keys = 0;
    let (mut quote, mut escaped) = (false, false);
    for b in text.bytes() {
        if escaped {
            escaped = false;
        } else if b == b'\\' && quote {
            escaped = true;
        } else if b == b'"' {
            quote = !quote;
        } else if b == b':' && !quote {
            keys += 1_usize;
        }
    }
    let mut todo = vec![&data];
    while let Some(node) = todo.pop() {
        if let Some(fields) = node.as_object() {
            keys = keys.checked_sub(fields.len()).ok_or(Reason::UnknownForm)?;
            todo.extend(fields.values());
        } else if let Some(items) = node.as_array() {
            todo.extend(items);
        }
    }
    if keys != 0 {
        return Err(Reason::UnknownForm);
    }
    Ok(data)
}

fn signature(data: &Value) -> Checked<String> {
    let fields = data.as_object().ok_or(Reason::UnknownForm)?;
    let mut kind = match fields.get("type") {
        Some(Value::String(word)) => word.clone(),
        None => "any".to_owned(),
        _ => return Err(Reason::UnknownForm),
    };
    if !matches!(
        kind.as_str(),
        "object" | "string" | "boolean" | "integer" | "number" | "array" | "null" | "any"
    ) {
        return Err(Reason::UnknownForm);
    }
    for (name, value) in fields {
        match name.as_str() {
            "title" | "description" | "$id" | "$schema" | "default" | "examples" | "type" => {}
            "enum" if value.as_array().is_some_and(|a| !a.is_empty()) => {}
            "properties" | "items" if value.is_object() => {}
            "required" if value.is_array() => {}
            "additionalProperties" if value.is_boolean() => {}
            "minimum" | "maximum" if value.is_number() => {
                write!(kind, " {name}={value}").map_err(|_failed| Reason::UnknownForm)?;
            }
            "minLength" | "maxLength" | "minItems" | "maxItems" | "minProperties"
            | "maxProperties"
                if value.is_u64() =>
            {
                write!(kind, " {name}={value}").map_err(|_failed| Reason::UnknownForm)?;
            }
            _ => return Err(Reason::UnknownForm),
        }
    }
    Ok(kind)
}

pub(super) fn accepts(work: &Work, writer: &Value, reader: &Value) -> Checked<bool> {
    work.draw(1)?;
    let a = signature(writer)?;
    let b = signature(reader)?;
    if scalar::tighter(Direction::Input, &a, &b)? {
        if writer.get("enum").is_some() {
            return Err(Reason::UnknownForm);
        }
        return Ok(false);
    }
    if let Some(values) = reader["enum"].as_array() {
        // An explicit choice list can cover the entire writer type. Ignore
        // alternatives that the writer's own type already excludes.
        let domain: &[Value] = match writer["type"].as_str() {
            Some("boolean") => &[Value::Bool(false), Value::Bool(true)],
            Some("null") => &[Value::Null],
            _ => &[],
        };
        if !domain.is_empty() {
            let sent = writer["enum"].as_array();
            work.draw((values.len() + sent.map_or(0, Vec::len)) as u64 * domain.len() as u64)?;
            return Ok(domain
                .iter()
                .all(|v| sent.is_some_and(|choices| !choices.contains(v)) || values.contains(v)));
        }
        let Some(old) = writer["enum"].as_array() else {
            return Ok(false);
        };
        let allowed: BTreeSet<_> = values.iter().map(enum_key).collect::<Checked<_>>()?;
        for v in old {
            if !allowed.contains(&enum_key(v)?) {
                return Ok(false);
            }
        }
    }
    if let Some(items) = reader.get("items") {
        let empty = Value::Object(Map::new());
        let old = writer.get("items").unwrap_or(&empty);
        if !accepts(work, old, items)? {
            return Ok(false);
        }
    }
    properties(work, writer, reader)
}

fn required(data: &Value) -> Checked<BTreeSet<&str>> {
    let mut result = BTreeSet::new();
    if let Some(names) = data["required"].as_array() {
        for name in names {
            let key = name.as_str().ok_or(Reason::UnknownForm)?;
            if !result.insert(key) {
                return Err(Reason::UnknownForm);
            }
        }
    }
    Ok(result)
}

fn properties(work: &Work, writer: &Value, reader: &Value) -> Checked<bool> {
    if !required(reader)?.is_subset(&required(writer)?) {
        return Ok(false);
    }
    let empty = Map::new();
    let send = writer["properties"].as_object().unwrap_or(&empty);
    let read = reader["properties"].as_object().unwrap_or(&empty);
    let open = writer["additionalProperties"] != false;
    if reader["additionalProperties"] == false
        && (open || send.keys().any(|k| !read.contains_key(k)))
    {
        return Ok(false);
    }
    for (key, next) in read {
        work.draw(1)?;
        match send.get(key) {
            Some(prior) if !accepts(work, prior, next)? => return Ok(false),
            None if open && !accepts(work, &Value::Object(Map::new()), next)? => return Ok(false),
            _ => {}
        }
    }
    Ok(true)
}

fn enum_key(v: &Value) -> Checked<String> {
    if v.is_object() || v.is_array() {
        return Err(Reason::UnknownForm);
    }
    if let Some(number) = v.as_number() {
        let text = number.to_string();
        if text.contains(['e', 'E']) {
            return Err(Reason::UnknownForm);
        }
        let trimmed = if text.contains('.') {
            text.trim_end_matches('0').trim_end_matches('.')
        } else {
            &text
        };
        return Ok(if trimmed == "-0" { "0" } else { trimmed }.to_owned());
    }
    Ok(v.to_string())
}
