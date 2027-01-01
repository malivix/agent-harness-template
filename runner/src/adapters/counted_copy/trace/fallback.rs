//! Direct optional-integer examples. The result alone cannot show its origin.
use super::super::{EvidenceFact, FALLBACK};
use super::{Examples, Reason, comparisons};
use std::path::Path;

/// Return the callable, first line, fallback line and literal. Check every
/// byte, including the receiver, so extra operations cannot change the result.
pub(crate) fn fallback_form<'a>(path: &Path, text: &'a str) -> Option<(&'a str, u32, u32, i32)> {
    let (prefix, body, end, line, site) = match path.extension()?.to_str()? {
        "py" => (
            "def ",
            "(value):\n    if value is None:\n        return ",
            "\n    return value\n",
            1,
            3,
        ),
        "go" => (
            "package main\n\nfunc ",
            "(value int, ok bool) int {\n    if !ok { return ",
            " }\n    return value\n}\n",
            3,
            4,
        ),
        "ts" => (
            "function ",
            "(value: number | null): number {\n    return value ?? ",
            ";\n}\n",
            1,
            2,
        ),
        "rs" => (
            "fn ",
            "(value: Option<i32>) -> i32 {\n    value.unwrap_or(",
            ")\n}\n",
            1,
            2,
        ),
        _ => return None,
    };
    let (name, number) = text
        .strip_prefix(prefix)?
        .strip_suffix(end)?
        .split_once(body)?;
    if !name.starts_with(|c: char| c.is_ascii_lowercase())
        || name.len() > 128
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return None;
    }
    let literal = number.parse::<i32>().ok()?;
    (number == literal.to_string()).then_some((name, line, site, literal))
}

pub(in crate::adapters::counted_copy) fn read(
    path: &Path,
    root: &Path,
    revision: &str,
    item: &str,
) -> Result<Vec<EvidenceFact>, Reason> {
    let Examples {
        report,
        data,
        bytes,
        walks,
    } = Examples::read(path, root, revision, "optional-integer-v1")?;
    let text = std::str::from_utf8(&bytes).map_err(|_error| Reason::Unreadable)?;
    let (name, line, _, literal) =
        fallback_form(Path::new(&report.path), text).ok_or(Reason::UnknownForm)?;
    let cases: Vec<(Option<i32>, i32)> =
        serde_json::from_slice(&data).map_err(|_error| Reason::UnknownForm)?;
    if name != report.function
        || line != report.line
        || cases.len() != walks.len()
        || cases.len() != report.original.tests.len()
    {
        return Err(Reason::UnknownForm);
    }
    let mut normal = 0u32;
    let mut equal = 0u32;
    for (i, (value, expected)) in cases.into_iter().enumerate() {
        let call = comparisons::position(&report, i, expected)?;
        if walks[call] != [usize::from(value.is_some())] || value.unwrap_or(literal) != expected {
            return Err(Reason::UnknownForm);
        }
        if value.is_some() {
            normal += 1;
            equal += u32::from(literal == expected);
        }
    }
    Ok([("normal", normal), ("equal", equal)]
        .into_iter()
        .map(|(key, value)| EvidenceFact {
            row: FALLBACK.into(),
            item: item.into(),
            path: Some(report.path.clone()),
            line: Some(line),
            value: f64::from(value),
            base: None,
            unit: Some(key.into()),
            tries: None,
            name: Some(name.into()),
            text: None,
        })
        .collect())
}
