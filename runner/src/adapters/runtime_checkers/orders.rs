//! Validate an instrumented Loom exploration. Distinct permutations can
//! produce the same result, so check the sequence numbers, not final states.
use super::{EvidenceFact, Reason};
use serde::Deserialize;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    revision: String,
    name: String,
    path: String,
    line: u32,
    tool: String,
    version: String,
    preemptions: u32,
    schedules: u32,
    completed: bool,
    cutoff: bool,
    checks: Vec<(u32, bool)>,
}

pub(super) fn read(text: &str, item: &str, tree: &str) -> Result<Vec<EvidenceFact>, Reason> {
    let data: Report = serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    if tree.is_empty() || data.revision != tree {
        return Err(Reason::OtherTree);
    }
    if data.format != 1
        || data.tool != "loom"
        || data.version != "0.7.3"
        || !super::source(&data.path, &data.name, "rust")
        || data.line == 0
    {
        return Err(Reason::UnknownForm);
    }
    if !data.completed
        || data.cutoff
        || data.schedules == 0
        || data.checks.len() != data.schedules as usize
    {
        return Err(Reason::ReportCut);
    }
    let mut failed = 0u32;
    for (i, (number, passed)) in data.checks.iter().enumerate() {
        if *number as usize != i + 1 {
            return Err(Reason::ReportCut);
        }
        failed += u32::from(!passed);
    }
    let values = [
        ("schedules", data.schedules),
        ("preemptions", data.preemptions),
        ("failed", failed),
    ];
    Ok(values
        .into_iter()
        .map(|(unit, value)| EvidenceFact {
            row: "schedules-explored".into(),
            item: item.into(),
            path: Some(data.path.clone()),
            line: Some(data.line),
            name: Some(data.name.clone()),
            value: f64::from(value),
            base: None,
            unit: Some(unit.into()),
            tries: None,
            text: None,
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn repeated_results_are_allowed_but_repeated_ids_are_not() {
        let form = serde_json::json!({"format":1,"name":"batch","path":"queue.rs","line":2,
            "tool":"loom","version":"0.7.3","revision":"new","completed":true,"cutoff":false,
            "schedules":2,"preemptions":2,"checks":[[1,true],[2,true]]});
        let check = |v: &serde_json::Value| read(&v.to_string(), "orders", "new");
        let facts = check(&form).unwrap();
        assert_eq!(facts[0].value, 2.0);
        assert_eq!(facts[2].value, 0.0);
        for (field, wrong) in [
            ("/completed", false.into()),
            ("/cutoff", true.into()),
            ("/schedules", 1.into()),
            ("/checks/1/0", 1.into()),
            ("/checks/1/1", 1.into()),
            ("/version", "other".into()),
            ("/revision", "old".into()),
            ("/preemptions", (-1).into()),
        ] {
            let mut bad = form.clone();
            *bad.pointer_mut(field).unwrap() = wrong;
            assert!(check(&bad).is_err(), "{field}");
        }
    }
}
