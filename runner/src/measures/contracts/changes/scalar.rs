//! An old input must fit the new reader. A new output must fit the old reader.
use super::{BTreeMap, Direction, Reason, ResultOf};

pub(in crate::measures::contracts) fn tighter(
    direction: Direction,
    old: &str,
    new: &str,
) -> ResultOf<bool> {
    let (a, b) = match direction {
        Direction::Input => (old, new),
        Direction::Output => (new, old),
    };
    let (left, values) = parts(a)?;
    let (right, limits) = parts(b)?;
    let accepts_null = |word: &str| word.split('|').any(|w| w == "null");
    if (accepts_null(left) || values.get("nullable") == Some(&"true"))
        && !(accepts_null(right)
            || matches!(right, "any" | "true")
            || limits.get("nullable") == Some(&"true"))
    {
        return Ok(true);
    }
    for word in left.split('|').filter(|w| *w != "null") {
        if !right.split('|').any(|wanted| {
            word == wanted
                || matches!(wanted, "any" | "true")
                || (word == "integer" && wanted == "number")
        }) {
            return Ok(true);
        }
    }
    for (key, value) in limits {
        if key == "nullable" {
            continue;
        }
        let previous = values.get(key).copied();
        if previous == Some(value) {
            continue;
        }
        if key == "additionalProperties" {
            if value == "false" {
                return Ok(true);
            }
            continue;
        }
        let upper = matches!(key, "maximum" | "maxLength" | "maxItems" | "maxProperties");
        if !upper && !matches!(key, "minimum" | "minLength" | "minItems" | "minProperties") {
            return Err(Reason::UnknownForm);
        }
        if matches!(key, "minLength" | "minItems" | "minProperties")
            && value.parse::<u64>() == Ok(0)
        {
            continue;
        }
        let Some(prior) = previous else {
            return Ok(true);
        };
        let order = compare_numbers(prior, value)?;
        if (upper && order.is_gt()) || (!upper && order.is_lt()) {
            return Ok(true);
        }
    }
    Ok(false)
}

fn parts(text: &str) -> ResultOf<(&str, BTreeMap<&str, &str>)> {
    let mut parts = text.split_ascii_whitespace();
    let kind = parts.next().ok_or(Reason::UnknownForm)?;
    if !kind.split('|').all(|k| {
        matches!(
            k,
            "boolean"
                | "integer"
                | "number"
                | "string"
                | "object"
                | "null"
                | "any"
                | "true"
                | "array"
        )
    }) {
        return Err(Reason::UnknownForm);
    }
    let mut limits = BTreeMap::new();
    for word in parts {
        let (key, value) = word.split_once('=').ok_or(Reason::UnknownForm)?;
        if limits.insert(key, value).is_some() {
            return Err(Reason::UnknownForm);
        }
    }
    Ok((kind, limits))
}

/// Integer bounds in a contract can exceed the exact range of a float.
fn compare_numbers(left: &str, right: &str) -> ResultOf<std::cmp::Ordering> {
    if let (Ok(x), Ok(y)) = (left.parse::<i128>(), right.parse::<i128>()) {
        return Ok(x.cmp(&y));
    }
    let numeric = |s: &str| {
        s.parse::<f64>()
            .ok()
            .filter(|n| n.is_finite())
            .ok_or(Reason::UnknownForm)
    };
    numeric(left)?
        .partial_cmp(&numeric(right)?)
        .filter(|ord| !ord.is_eq())
        .ok_or(Reason::UnknownForm)
}
