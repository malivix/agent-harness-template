//! Count answers to declared questions. A missing result is not a timeout.
use super::{EvidenceFact, Reason};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    name: String,
    language: String,
    tool: String,
    version: String,
    settings: String,
    ids: Vec<String>,
    head: Run,
    bases: Vec<Run>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    revision: String,
    complete: bool,
    results: Vec<Answer>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Answer {
    id: String,
    status: String,
}

#[derive(Clone, Copy)]
enum Kind {
    Queries,
    Repeats,
}

impl Kind {
    fn count(self, run: &Run, expected: &BTreeSet<&str>, revision: &str) -> Result<f64, Reason> {
        if revision.is_empty() || run.revision != revision {
            return Err(Reason::OtherTree);
        }
        if !run.complete || run.results.len() != expected.len() {
            return Err(Reason::ReportCut);
        }
        let mut left = expected.clone();
        let mut part = 0_u32;
        for answer in &run.results {
            if !left.remove(answer.id.as_str()) {
                return Err(Reason::UnclearLink);
            }
            match (self, answer.status.as_str()) {
                (Self::Queries, "timeout" | "unknown") | (Self::Repeats, "passed") => part += 1,
                (Self::Queries, "sat" | "unsat") | (Self::Repeats, "failed") => {}
                _ => return Err(Reason::UnknownForm),
            }
        }
        Ok(f64::from(part))
    }
}

fn label(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"_.:-".contains(&c))
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let data: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if data.format != 1
        || !label(&data.name)
        || !label(&data.version)
        || data.settings.len() != 64
        || !data.settings.bytes().all(|c| c.is_ascii_hexdigit())
    {
        return Err(Reason::UnknownForm);
    }
    let kind = match (row, data.tool.as_str(), data.language.as_str()) {
        ("solver-timeout-share", "z3", "rust" | "python") => Kind::Queries,
        ("proof-stability", "kani", "rust") => Kind::Repeats,
        _ => return Err(Reason::UnknownForm),
    };
    let ids: BTreeSet<_> = data.ids.iter().map(String::as_str).collect();
    if ids.is_empty() || ids.len() != data.ids.len() || ids.iter().any(|id| !label(id)) {
        return Err(Reason::UnknownForm);
    }
    let all = f64::from(u32::try_from(ids.len()).map_err(|_error| Reason::TooLarge)?);
    let part = kind.count(&data.head, &ids, tree)?;
    let (part_label, before) = match kind {
        Kind::Queries => {
            let ([base], [old]) = (bases, data.bases.as_slice()) else {
                return Err(Reason::NoBaseReport);
            };
            ("unanswered", Some(kind.count(old, &ids, base)?))
        }
        Kind::Repeats => {
            if ids.len() < 2 || !data.bases.is_empty() {
                return Err(Reason::UnknownForm);
            }
            ("passed", None)
        }
    };
    let fact = |unit: &str, value, base| EvidenceFact {
        row: row.into(),
        item: item.into(),
        name: Some(data.name.clone()),
        path: None,
        line: None,
        value,
        base,
        unit: Some(unit.into()),
        tries: None,
        text: None,
    };
    Ok(vec![
        fact(part_label, part, before),
        fact("all", all, before.map(|_| all)),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn missing_answers_and_unscheduled_retries_are_unknown() {
        let answers =
            serde_json::json!([{"id":"a","status":"unknown"},{"id":"b","status":"unsat"}]);
        let report = serde_json::json!({"format":1,"name":"pieces","tool":"z3","version":"5.5.0.0",
            "language":"python","settings":"a".repeat(64),"ids":["b","a"],
            "head":{"revision":"new","complete":true,"results":answers},
            "bases":[{"revision":"old","complete":true,"results":answers}]});
        let read_form = |data: &serde_json::Value| {
            read(
                "solver-timeout-share",
                &data.to_string(),
                "questions",
                "new",
                &["old".into()],
            )
        };
        let facts = read_form(&report).unwrap();
        assert_eq!(facts[0].base, Some(1.0));
        assert_eq!(facts[1].base, Some(2.0));
        for (field, wrong) in [
            ("/format", 2.into()),
            ("/tool", "unknown".into()),
            ("/settings", "".into()),
            ("/head/complete", false.into()),
            ("/head/revision", "old".into()),
            ("/head/results/1/id", "a".into()),
            ("/ids/1", "b".into()),
            ("/head/results/1/status", "passed".into()),
            ("/bases", serde_json::json!([])),
            ("/bases/0/revision", "new".into()),
            ("/bases/0/results", serde_json::json!([])),
        ] {
            let mut bad = report.clone();
            *bad.pointer_mut(field).unwrap() = wrong;
            assert!(read_form(&bad).is_err(), "{field}");
        }
    }
}
