//! Check the selected response, including the status and the JSON media type.
use super::{Contract, Example, Reason};
use crate::{
    engine::Work,
    formats::{ContractOperation, ContractType},
};
use serde_json::Value;

type ResultOf<T> = Result<T, Reason>;

pub(super) fn check(
    specs: &[&Contract],
    e: &Example,
    work: &Work,
) -> ResultOf<Option<&'static str>> {
    let path = path(&e.url)?;
    let mut best = None;
    let mut tied = false;
    for &spec in specs {
        work.draw(1 + spec.operations.len() as u64)?;
        for op in &spec.operations {
            work.draw((op.name.len() + path.len()) as u64)?;
            let Some((method, pattern)) = op.name.split_once(' ') else {
                continue;
            };
            if method != e.method || !matches_path(pattern, path) {
                continue;
            }
            let exact = pattern == path;
            match best {
                Some((was, _, _)) if was == exact => tied = true,
                Some((true, _, _)) => {}
                _ => {
                    best = Some((exact, spec, op));
                    tied = false;
                }
            }
        }
    }
    let (_, spec, op) = best.filter(|_| !tied).ok_or(Reason::UnknownForm)?;
    let Some(written) = response(op, e.status, work)? else {
        return Ok(Some(
            "The test response has no matching status or JSON media type.",
        ));
    };
    if (Schema { spec, work }).accepts(written, &e.body, 0)? {
        Ok(None)
    } else {
        Ok(Some(
            "The test response does not fit the declared JSON schema.",
        ))
    }
}

fn path(url: &str) -> ResultOf<&str> {
    let url = url.split(['?', '#']).next().ok_or(Reason::UnknownForm)?;
    if url.starts_with('/') {
        return Ok(url);
    }
    let (_, rest) = url.split_once("://").ok_or(Reason::UnknownForm)?;
    Ok(rest.find('/').map_or("/", |i| &rest[i..]))
}
fn matches_path(pattern: &str, path: &str) -> bool {
    let mut parts = path.split('/');
    pattern.split('/').all(|seg| {
        parts.next().is_some_and(|p| {
            p == seg || (!p.is_empty() && seg.starts_with('{') && seg.ends_with('}'))
        })
    }) && parts.next().is_none()
}

fn response<'a>(op: &'a ContractOperation, status: u16, work: &Work) -> ResultOf<Option<&'a str>> {
    work.draw((op.outputs.len() * 4) as u64)?;
    for code in [
        status.to_string(),
        format!("{}XX", status / 100),
        "default".into(),
    ] {
        let mut found = false;
        let mut best = None;
        for (name, ty) in &op.outputs {
            work.draw(name.len() as u64)?;
            let (key, media) = name.split_once(' ').unwrap_or((name, ""));
            if key != code {
                continue;
            }
            found = true;
            let rank = match media
                .split(';')
                .next()
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase()
                .as_str()
            {
                "application/json" => 3,
                "application/*" => 2,
                "*/*" => 1,
                _ => continue,
            };
            if best.is_some_and(|(r, _)| r == rank) {
                return Err(Reason::UnknownForm);
            }
            if best.is_none_or(|(r, _)| r < rank) {
                best = Some((rank, ty.as_deref().unwrap_or("any")));
            }
        }
        if found {
            return Ok(best.map(|(_, ty)| ty));
        }
    }
    Ok(None)
}
struct Schema<'a> {
    spec: &'a Contract,
    work: &'a Work,
}
impl Schema<'_> {
    fn accepts(&self, name: &str, v: &Value, depth: u8) -> ResultOf<bool> {
        if depth > 48 {
            return Err(Reason::TooDeep);
        }
        self.work
            .draw((name.len() + self.spec.types.len() + 1) as u64)?;
        let mut types = self.spec.types.iter().filter(|t| t.name == name);
        if let Some(t) = types.next() {
            if types.next().is_some() {
                return Err(Reason::UnknownForm);
            }
            return self.named(t, v, depth + 1);
        }
        if let Some(bracket) = name.strip_prefix('[') {
            let (item, limits) = bracket.rsplit_once(']').ok_or(Reason::UnknownForm)?;
            if v.is_null() && nullable(limits) {
                return Ok(true);
            }
            if !bounds(limits.split_whitespace(), v)? {
                return Ok(false);
            }
            let Some(items) = v.as_array() else {
                return Ok(false);
            };
            for child in items {
                if !self.accepts(item, child, depth + 1)? {
                    return Ok(false);
                }
            }
            return Ok(true);
        }
        if name
            .split_whitespace()
            .any(|w| w == "additionalProperties=false")
            && v.as_object().is_some_and(|o| !o.is_empty())
        {
            return Ok(false);
        }
        scalar(name, v)
    }
    fn named(&self, t: &ContractType, v: &Value, depth: u8) -> ResultOf<bool> {
        self.work.draw(t.fields.len() as u64)?;
        let mut choice = false;
        let mut member = false;
        if t.requires_object && !v.is_object() {
            return Ok(false);
        }
        let mut closed = false;
        for f in &t.fields {
            if f.written.is_empty() {
                choice = true;
                member |= v.as_str() == Some(&f.name);
            } else if f.name.is_empty() {
                if !scalar(&f.written, v)? {
                    return Ok(false);
                }
                closed = f
                    .written
                    .split_whitespace()
                    .any(|w| w == "additionalProperties=false");
            } else if f.name.starts_with('(') || f.name == "*" {
                return Err(Reason::UnknownForm);
            } else {
                if !v.is_object() {
                    continue;
                }
                let fits = match v.get(&f.name) {
                    Some(child) => self.accepts(&f.written, child, depth)?,
                    None => !f.is_needed,
                };
                if !fits {
                    return Ok(false);
                }
            }
        }
        if choice && !v.is_string() {
            return Err(Reason::UnknownForm);
        }
        if closed && let Some(map) = v.as_object() {
            for k in map.keys() {
                self.work.draw(t.fields.len() as u64)?;
                if !t.fields.iter().any(|f| !f.name.is_empty() && f.name == *k) {
                    return Ok(false);
                }
            }
        }
        Ok(!choice || member)
    }
}
fn nullable(name: &str) -> bool {
    name.split_whitespace()
        .any(|word| word == "nullable=true" || word.split('|').any(|w| w == "null"))
}
fn scalar(name: &str, v: &Value) -> ResultOf<bool> {
    let mut words = name.split_whitespace();
    let kind = words.next().ok_or(Reason::UnknownForm)?;
    if v.is_null() && nullable(name) {
        return Ok(true);
    }
    if !bounds(words, v)? {
        return Ok(false);
    }
    let mut fits = false;
    for part in kind.split('|') {
        fits |= match part {
            "true" | "any" => true,
            "false" => false,
            "object" => v.is_object(),
            "integer" => v.as_f64().is_some_and(|n| n.fract() == 0.0),
            "number" => v.is_number(),
            "string" => v.is_string(),
            "boolean" => v.is_boolean(),
            "null" => v.is_null(),
            _ => return Err(Reason::UnknownForm),
        };
    }
    Ok(fits)
}

fn bounds<'a>(limits: impl Iterator<Item = &'a str>, v: &Value) -> ResultOf<bool> {
    for limit in limits {
        let (key, value) = limit.split_once('=').ok_or(Reason::UnknownForm)?;
        let ok = match key {
            "required" => !v.is_object() || v.get(value).is_some(),
            "minItems" | "maxItems" if v.is_array() => {
                let size = value
                    .parse::<usize>()
                    .map_err(|_value| Reason::UnknownForm)?;
                let len = v.as_array().map_or(0, Vec::len);
                if key == "minItems" {
                    len >= size
                } else {
                    len <= size
                }
            }
            "minimum" | "maximum" if v.is_number() => {
                let n = v.as_i64().ok_or(Reason::UnknownForm)?;
                let bound = value.parse::<i64>().map_err(|_value| Reason::UnknownForm)?;
                if key == "minimum" {
                    n >= bound
                } else {
                    n <= bound
                }
            }
            "minimum"
            | "maximum"
            | "minItems"
            | "maxItems"
            | "nullable"
            | "additionalProperties"
            | "example"
            | "format" => true,
            _ => return Err(Reason::UnknownForm),
        };
        if !ok {
            return Ok(false);
        }
    }
    Ok(true)
}
