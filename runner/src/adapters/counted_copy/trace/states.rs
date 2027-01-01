//! Match each recorded request to its test and to the transition table.
use super::super::{EvidenceFact, STATES, text_of};
use super::{Reason, Report, source};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Suite {
    states: Vec<String>,
    walks: Vec<(String, String)>,
}

pub(in crate::adapters::counted_copy) fn read(
    path: &Path,
    root: &Path,
    revision: &str,
    item: &str,
) -> Result<Vec<EvidenceFact>, Reason> {
    let text = text_of(path)?;
    if text.len() > 8 << 20 || revision.is_empty() {
        return Err(Reason::UnknownForm);
    }
    let report: Report = serde_json::from_str(&text).map_err(|_error| Reason::UnknownForm)?;
    if report.comparison_suite.as_deref() != Some("state-requests-v1") || report.calls.len() > 256 {
        return Err(Reason::UnknownForm);
    }
    let walks = report.check(revision)?;
    let inputs = &report.original.input;
    let data = source::verified(root, &report.suite, &inputs.suite)?;
    let bytes = source::verified(root, &report.path, &inputs.source)?;
    let suite: Suite = serde_json::from_slice(&data).map_err(|_error| Reason::UnknownForm)?;
    let n = suite.states.len();
    let valid = |s: &String| {
        (1..=48).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    };
    if !(2..=4).contains(&n)
        || !suite.states.iter().all(valid)
        || suite.states.iter().collect::<BTreeSet<_>>().len() != n
    {
        return Err(Reason::UnknownForm);
    }
    let table = table(&report, &bytes, n)?;
    let counts = suite.replay(&report, &walks, &table)?;
    Ok(counts
        .into_iter()
        .map(|(key, value)| EvidenceFact {
            row: STATES.into(),
            item: item.into(),
            path: Some(report.path.clone()),
            line: Some(report.line),
            value: f64::from(value),
            base: None,
            unit: Some(key),
            tries: None,
            name: Some(report.function.clone()),
            text: None,
        })
        .collect())
}

fn table(report: &Report, bytes: &[u8], n: usize) -> Result<Vec<usize>, Reason> {
    let name = &report.function;
    if !name.starts_with(|c: char| c.is_ascii_lowercase())
        || !name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
        || name.len() > 128
    {
        return Err(Reason::UnknownForm);
    }
    let lang = report.path.rsplit('.').next();
    let (header, open, close, end, line) = match lang {
        Some("py") => (format!("def {name}(state, event):"), "[", "]", "\n", 1),
        Some("rs") => (
            format!("fn {name}(state: usize, event: usize) -> i32 {{"),
            "[",
            "]",
            ";\n}\n",
            1,
        ),
        Some("go") => (
            format!("package main\n\nfunc {name}(state int, event int) int {{"),
            "[...]int{",
            "}",
            ";\n}\n",
            3,
        ),
        Some("ts") => (
            format!("function {name}(state: number, event: number): number {{"),
            "[",
            "]",
            ";\n}\n",
            1,
        ),
        _ => return Err(Reason::UnknownForm),
    };
    let body = std::str::from_utf8(bytes)
        .map_err(|_error| Reason::Unreadable)?
        .strip_prefix(&format!("{header}\n    return {open}"))
        .and_then(|s| s.strip_suffix(&format!("{close}[state * {n} + event]{end}")))
        .ok_or(Reason::UnknownForm)?;
    let entries: Vec<_> = body.split(", ").take(n * n + 1).collect();
    if report.line != line
        || entries.len() != n * n
        || entries.iter().any(|b| !matches!(*b, "0" | "1"))
    {
        return Err(Reason::UnknownForm);
    }
    Ok(entries.iter().map(|s| usize::from(*s == "1")).collect())
}

impl Suite {
    fn replay(
        &self,
        report: &Report,
        walks: &[Vec<usize>],
        table: &[usize],
    ) -> Result<BTreeMap<String, u8>, Reason> {
        let n = self.states.len();
        let digit = |b: u8| usize::from(b.wrapping_sub(b'0'));
        let pair = |i: usize, j: usize| format!("{}>{}", self.states[i], self.states[j]);
        let mut observed = BTreeMap::new();
        for a in 0..n {
            for b in 0..n {
                observed.insert(pair(a, b), 0);
            }
        }
        let mut pos = 0;
        if self.walks.len() != report.original.tests.len() {
            return Err(Reason::ReportCut);
        }
        for (i, (requests, replies)) in self.walks.iter().enumerate() {
            let test = &report.original.tests[i];
            if replies.is_empty()
                || requests.len() != replies.len() + 1
                || test.calls != replies.len()
                || test.id != format!("case-{i}")
                || test.observed != crate::sha256::hex(replies.as_bytes())
            {
                return Err(Reason::ReportCut);
            }
            let mut state = digit(requests.as_bytes()[0]);
            let mut previous: Option<usize> = None;
            for (step, (request, reply)) in
                requests.bytes().skip(1).zip(replies.bytes()).enumerate()
            {
                let event = digit(request);
                let ok = digit(reply);
                let call = report.calls.get(pos).ok_or(Reason::ReportCut)?;
                if state >= n
                    || event >= n
                    || table[state * n + event] != ok
                    || call.test != test.id
                    || call.id != step
                    || walks[pos] != [state, event, ok]
                {
                    return Err(Reason::UnknownForm);
                }
                pos += 1;
                // Zero is untried. One means accepted, two refused.
                observed.insert(pair(state, event), if ok == 1 { 1 } else { 2 });
                if ok == 0 {
                    previous = None;
                    continue;
                }
                if let Some(from) = previous {
                    observed.insert(format!("{}>{}", self.states[from], pair(state, event)), 1);
                }
                previous = Some(state);
                state = event;
            }
        }
        if pos != walks.len() {
            return Err(Reason::ReportCut);
        }
        Ok(observed)
    }
}
