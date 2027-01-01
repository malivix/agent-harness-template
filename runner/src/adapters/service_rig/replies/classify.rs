//! Match only unambiguous method and path pairs. A concrete path wins.
use super::{BTreeSet, ContractOperation, Document, Exchange, Reason, Work, response};
use serde_json::Value;

pub(super) fn candidates<'a>(
    doc: &'a Document,
    r: &Exchange,
    prefix: &str,
    work: &Work,
) -> Result<Vec<&'a ContractOperation>, Reason> {
    let Some(path) = r
        .path
        .split(['?', '#'])
        .next()
        .and_then(|p| p.strip_prefix(prefix))
        .filter(|p| p.starts_with('/'))
    else {
        return Ok(Vec::new());
    };
    let mut matched = Vec::new();
    for op in &doc.spec.operations {
        work.draw((op.name.len() + path.len()) as u64)?;
        let (method, pattern) = op.name.split_once(' ').ok_or(Reason::UnknownForm)?;
        if method != r.method {
            continue;
        }
        if pattern == path {
            return Ok(vec![op]);
        }
        if response::matches_path(pattern, path) {
            matched.push(op);
        }
    }
    Ok(matched)
}

fn nonempty(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
        Value::String(s) => !s.trim().is_empty(),
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64() != Some(0.0),
    }
}
pub(super) fn status(r: &Exchange) -> BTreeSet<&'static str> {
    let mut issues = BTreeSet::new();
    if !(100..600).contains(&r.status) {
        issues.insert("invalid");
    }
    if r.method == "GET" && r.status == 201 {
        issues.insert("created");
    }
    if !r.valid && (500..600).contains(&r.status) {
        issues.insert("server");
    }
    if (200..300).contains(&r.status)
        && r.body.first().is_some_and(|v| {
            ["error", "errors"]
                .iter()
                .any(|key| v.get(*key).is_some_and(nonempty))
        })
    {
        issues.insert("envelope");
    }
    issues
}

fn header(ty: &str, raw: &str) -> Result<Option<Value>, Reason> {
    match ty.split_whitespace().next() {
        Some("integer" | "number" | "boolean") => Ok(serde_json::from_str(raw).ok()),
        Some("string" | "any") => Ok(Some(Value::String(raw.into()))),
        _ => Err(Reason::UnknownForm),
    }
}

pub(super) fn contract(
    doc: &Document,
    op: &ContractOperation,
    r: &Exchange,
    work: &Work,
) -> Result<BTreeSet<&'static str>, Reason> {
    let mut issues = BTreeSet::new();
    let schema = response::Schema {
        spec: &doc.spec,
        work,
    };
    work.draw((op.outputs.len() * 3) as u64)?;
    let code = [
        r.status.to_string(),
        format!("{}XX", r.status / 100),
        "default".into(),
    ]
    .into_iter()
    .find(|code| {
        op.outputs
            .iter()
            .any(|(key, _)| key.split(' ').next() == Some(code))
    });
    let Some(code) = code else {
        return Ok(BTreeSet::from(["status"]));
    };
    let mut empty = false;
    for (key, written) in &op.outputs {
        work.draw((key.len() + op.name.len()) as u64)?;
        empty |= key == &code;
        let Some((status, part)) = key.split_once(' ') else {
            continue;
        };
        let Some(name) = part.strip_prefix("header ").filter(|_| status == code) else {
            continue;
        };
        work.draw((r.headers.len() * (name.len() + 1)) as u64)?;
        let mut headers = r
            .headers
            .iter()
            .filter(|(k, _)| k.eq_ignore_ascii_case(name));
        let Some((_, raw)) = headers.next() else {
            if doc.required.contains(&(op.name.clone(), key.clone())) {
                issues.insert("header");
            }
            continue;
        };
        if headers.next().is_some() {
            return Err(Reason::UnknownForm);
        }
        work.draw(raw.len() as u64)?;
        let ty = written.as_deref().unwrap_or("any");
        match header(ty, raw)? {
            Some(value) if schema.accepts(ty, &value, 0)? => {}
            _ => {
                issues.insert("header");
            }
        }
    }
    let fits = if empty || r.method == "HEAD" || matches!(r.status, 204 | 304) {
        r.body.is_empty()
    } else {
        let status = u16::try_from(r.status).map_err(|_error| Reason::UnknownForm)?;
        match (response::response(op, status, work)?, r.body.first()) {
            (Some(ty), Some(value)) => schema.accepts(ty, value, 0)?,
            (None, _) => return Err(Reason::UnknownForm),
            (Some(_), None) => false,
        }
    };
    if !fits {
        issues.insert("body");
    }
    Ok(issues)
}

pub(super) fn explain(problem: &str) -> &'static str {
    match problem {
        "status" => "The contract does not list this response status.",
        "header" => "A required header is missing or a header has the wrong type.",
        "body" => "The response body does not match the contract.",
        "invalid" => "The response status is outside 100 through 599.",
        "created" => "GET returned a creation status.",
        "server" => "The server reported a failure for an input the schema rejects.",
        _ => "A success response contains a nonempty error field.",
    }
}
