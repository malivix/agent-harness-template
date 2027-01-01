//! Count representable steps to a separately rounded binary64 reference.
use super::{EvidenceFact, Reason, records};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    language: String,
    name: String,
    path: String,
    line: u32,
    precision: String,
    reference: String,
    inputs: Vec<(String, String)>,
    limit: Option<u64>,
    head: Run,
    bases: Vec<Run>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    revision: String,
    complete: bool,
    results: Vec<(String, String)>,
}

/// One point for both zeroes. Positive and negative subnormals abut it.
fn rank(s: &str) -> Result<u64, Reason> {
    const SIGN: u64 = 1 << 63;
    if s.len() != 16 || !s.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err(Reason::UnknownForm);
    }
    let bits = u64::from_str_radix(s, 16).map_err(|_error| Reason::UnknownForm)?;
    if !f64::from_bits(bits).is_finite() {
        return Err(Reason::Undefined);
    }
    let magnitude = bits & !SIGN;
    Ok(if bits & SIGN == 0 {
        SIGN + magnitude
    } else {
        SIGN - magnitude
    })
}

impl Run {
    fn maximum(&self, revision: &str, inputs: &[(String, String)]) -> Result<u64, Reason> {
        if self.revision != revision || revision.is_empty() {
            return Err(Reason::OtherTree);
        }
        if !self.complete || self.results.len() != inputs.len() || inputs.is_empty() {
            return Err(Reason::ReportCut);
        }
        let mut labels = BTreeSet::new();
        let mut largest = 0;
        for ((key, expected), (id, actual)) in inputs.iter().zip(&self.results) {
            if key != id || !records::label(key) || !labels.insert(key) {
                return Err(Reason::UnclearLink);
            }
            largest = largest.max(rank(expected)?.abs_diff(rank(actual)?));
        }
        Ok(largest)
    }
}

pub(super) fn read(
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let d: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if d.format != 1
        || d.precision != "binary64"
        || !matches!(d.reference.as_str(), "rational" | "decimal")
        || d.line == 0
        || !matches!(d.language.as_str(), "rust" | "python")
        || !records::source(&d.path, &d.name, &d.language)
    {
        return Err(Reason::UnknownForm);
    }
    let (base, old) = records::comparison(bases, &d.bases)?;
    let now = d.head.maximum(tree, &d.inputs)?;
    let prior = old.maximum(base, &d.inputs)?;
    let (unit, basis) = match d.limit {
        Some(limit) if now > limit => (
            "over_budget",
            format!("The error exceeds the declared limit of {limit} steps"),
        ),
        Some(limit) => (
            "within_budget",
            format!("The error is within the declared limit of {limit} steps"),
        ),
        None => (
            "steps",
            "Compared with the same inputs at the merge base".to_owned(),
        ),
    };
    let note = format!(
        "Largest distance in representable binary64 steps across {} inputs. {basis}",
        d.inputs.len()
    );
    // The transport uses f64. Two exact halves retain all 64 bits of a large distance.
    let mut facts = Vec::new();
    for (key, shift) in [(unit, 0), ("high", 32)] {
        let half = |n: u64| {
            u32::try_from((n >> shift) & u64::from(u32::MAX))
                .map(f64::from)
                .map_err(|_error| Reason::TooLarge)
        };
        facts.push(EvidenceFact {
            row: "numeric-error".into(),
            item: item.into(),
            path: Some(d.path.clone()),
            line: Some(d.line),
            name: Some(d.name.clone()),
            value: half(now)?,
            base: Some(half(prior)?),
            unit: Some(key.into()),
            tries: None,
            text: Some(note.clone()),
        });
    }
    Ok(facts)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn zero_is_one_point_even_when_crossing_signs() {
        let gap = |a, b| rank(a).unwrap().abs_diff(rank(b).unwrap());
        assert_eq!(gap("8000000000000000", "0000000000000000"), 0);
        assert_eq!(gap("8000000000000001", "0000000000000001"), 2);
        assert_eq!(gap("3ff0000000000000", "3ff0000000000001"), 1);
        assert_eq!(
            gap("bff0000000000000", "3ff0000000000001"),
            0x7fe0_0000_0000_0001
        );
        assert_eq!(rank("7ff0000000000000"), Err(Reason::Undefined));
        assert_eq!(rank("7ff8000000000000"), Err(Reason::Undefined));
        assert_eq!(rank("+000000000000000"), Err(Reason::UnknownForm));
    }
}
