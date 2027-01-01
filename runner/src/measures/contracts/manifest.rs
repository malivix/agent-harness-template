//! Compare only paired descriptions supplied by the project. No source or network discovery.
use super::{Answers, Contract, Formats, Gap, MeasureId, Reason, SideSet, View, documents};
use crate::engine::{
    Work,
    answer::{BaseMatch, BaseValue, Finding, LineRange, Place, Value},
};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};

pub(super) const DRIFT: MeasureId = MeasureId("code-spec-drift");
pub(super) const SIGNALS: MeasureId = MeasureId("entries-with-signals");
type Read<T> = Result<T, Reason>;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Manifest {
    contract: String,
    language: String,
    #[serde(default)]
    prefix: String,
    #[serde(default)]
    common: Signals,
    operations: Vec<Operation>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Operation {
    method: String,
    path: String,
    #[serde(default)]
    signals: Signals,
}
#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct Signals {
    metrics: Option<bool>,
    logs: Option<bool>,
    traces: Option<bool>,
}

#[derive(Default)]
struct Record {
    pair: String,
    checked: usize,
    confirmed: BTreeSet<String>,
    issues: BTreeMap<String, &'static str>,
    open: bool,
}

type Records = BTreeMap<Arc<Path>, Record>;

pub(super) fn answer(view: &View<'_>, out: &mut Answers<'_>, row: MeasureId) -> Read<()> {
    let mut previous = Vec::new();
    for (i, input) in view.base_formats()?.iter().enumerate() {
        previous.push(records(view, out, row, input, SideSet::base(i))?);
    }
    let head = records(view, out, row, view.formats()?, SideSet::HEAD)?;
    if head.is_empty() {
        return Err(Reason::NothingDeclared);
    }
    for base in &previous {
        view.work().draw(base.len() as u64)?;
        for (path, old) in base {
            if head
                .get(path)
                .is_none_or(|current| current.pair != old.pair)
            {
                out.unknown(row, Gap::file(path, Reason::PartUnread));
            }
        }
    }
    for (path, current) in head {
        out.looked(row, current.checked as u64);
        if current.open {
            out.unknown(row, Gap::file(&path, Reason::PartUnread));
        }
        for (key, note) in current.issues {
            let place = Place::lines(&path, LineRange::one(1))
                .named(&format!("{}-{key}", &current.pair[..16]));
            let mut finding = Finding::new(place, note);
            finding.sides.head = Value::count(u64::from(row == DRIFT));
            for base in &previous {
                let prior = base.get(&path).filter(|r| r.pair == current.pair);
                let existing = prior.is_some_and(|r| r.issues.contains_key(&key));
                if prior.is_none_or(|r| r.open && !existing && !r.confirmed.contains(&key)) {
                    finding
                        .at_base
                        .push(BaseMatch::NotKnown(Gap::file(&path, Reason::PartUnread)));
                    finding
                        .sides
                        .bases
                        .push(BaseValue::Unknown(Reason::PartUnread));
                } else {
                    finding.at_base.push(BaseMatch::from(existing));
                    let value = Value::count(u64::from(existing == (row == DRIFT)));
                    finding.sides.bases.push(BaseValue::same(value));
                }
            }
            out.finding(row, finding);
        }
    }
    // Every pair was read and uniquely matched. An unresolved operation
    // cannot supply evidence for a different operation in that pair.
    if view.all_files_available() {
        out.weighed(row);
    }
    Ok(())
}

fn records(
    view: &View<'_>,
    out: &mut Answers<'_>,
    row: MeasureId,
    input: &Formats,
    side: SideSet,
) -> Read<Records> {
    let docs = documents(view, out, row, input, side)?;
    let mut records = Records::new();
    let mut pairs = BTreeSet::new();
    for (id, file) in view.sources().numbered() {
        if !file.side.has(side)
            || !file.class.may_get_finding()
            || !file
                .path
                .file_name()
                .and_then(|s| s.to_str())
                .is_some_and(|s| s.ends_with(".operations.json"))
        {
            continue;
        }
        if file.hidden {
            return Err(Reason::HiddenByGit);
        }
        out.inspected(row, side, id);
        let text = view.read_text(file)?;
        let manifest = Manifest::read(&text, view.work())?;
        if !matches!(
            manifest.language.as_str(),
            "rust" | "go" | "python" | "typescript"
        ) {
            return Err(Reason::UnknownForm);
        }
        view.work().draw(docs.len() as u64)?;
        let contract = docs
            .iter()
            .find(|doc| doc.path.as_ref() == Path::new(&manifest.contract))
            .ok_or(Reason::PartUnread)?;
        let key = format!("{}\n{}", manifest.language, contract.path.display());
        let pair = crate::sha256::hex(key.as_bytes());
        if !pairs.insert(pair.clone()) {
            return Err(Reason::UnknownForm);
        }
        let mut record = manifest.compare(row, contract, view.work())?;
        record.pair = pair;
        records.insert(Arc::clone(&file.path), record);
    }
    Ok(records)
}

impl Manifest {
    fn read(text: &str, work: &Work) -> Read<Self> {
        // Derived struct readers also accept positional arrays. Require names
        // and read the original text again so duplicate keys are rejected.
        work.draw(text.len() as u64)?;
        let doc: serde_json::Value =
            serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
        let operations = doc
            .get("operations")
            .and_then(serde_json::Value::as_array)
            .ok_or(Reason::UnknownForm)?;
        if doc.get("common").is_some_and(|s| !s.is_object())
            || operations
                .iter()
                .any(|op| !op.is_object() || op.get("signals").is_some_and(|s| !s.is_object()))
        {
            return Err(Reason::UnknownForm);
        }
        serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)
    }

    fn compare(self, row: MeasureId, spec: &Contract, work: &Work) -> Read<Record> {
        let mut published = BTreeSet::new();
        for op in &spec.operations {
            work.draw(1 + op.name.len() as u64)?;
            if op.name.starts_with("webhook ") {
                continue;
            }
            let (method, path) = op.name.split_once(' ').ok_or(Reason::UnknownForm)?;
            if path.split('/').any(|s| s.starts_with(':'))
                || !published.insert(operation(method, "", path)?)
            {
                return Err(Reason::UnknownForm);
            }
        }
        let mut built = BTreeMap::new();
        for op in self.operations {
            work.draw((self.prefix.len() + op.path.len() + op.method.len() + 1) as u64)?;
            let key = operation(&op.method, &self.prefix, &op.path)?;
            if built.insert(key, op.signals).is_some() {
                return Err(Reason::UnknownForm);
            }
        }
        let mut report = Record::default();
        for (key, signals) in built {
            if published.remove(&key) {
                report.checked += 1;
                if row == SIGNALS {
                    report.instrumented(&key, &self.common, &signals);
                }
            } else {
                report.disagree(row,&key,"build","The public build description includes an operation missing from its API specification.");
            }
        }
        for key in published {
            report.disagree(row,&key,"document","The API specification includes an operation missing from its public build description.");
        }
        if report.checked == 0 {
            report.open = true;
        }
        Ok(report)
    }
}

impl Record {
    fn disagree(&mut self, row: MeasureId, key: &str, side: &str, note: &'static str) {
        if row == DRIFT {
            self.checked += 1;
            self.issues.insert(format!("{side}-{key}"), note);
        } else {
            self.open = true;
        }
    }
    fn instrumented(&mut self, key: &str, common: &Signals, signals: &Signals) {
        for (label, shared, local, note) in [
            (
                "metric",
                common.metrics,
                signals.metrics,
                "A public operation has no recorded metric.",
            ),
            (
                "log",
                common.logs,
                signals.logs,
                "A public operation has no recorded log.",
            ),
            (
                "trace",
                common.traces,
                signals.traces,
                "A public operation has no recorded trace.",
            ),
        ] {
            let id = format!("{label}-{key}");
            if shared == Some(true) || local == Some(true) {
                self.confirmed.insert(id);
            } else if local == Some(false) {
                self.issues.insert(id, note);
            } else {
                self.open = true;
            }
        }
    }
}

fn operation(method: &str, prefix: &str, path: &str) -> Read<String> {
    let method = method.to_ascii_uppercase();
    if !matches!(
        method.as_str(),
        "GET" | "PUT" | "POST" | "PATCH" | "DELETE" | "HEAD" | "OPTIONS" | "TRACE" | "QUERY"
    ) || !path.starts_with('/')
        || !(prefix.is_empty() || prefix.starts_with('/'))
    {
        return Err(Reason::UnknownForm);
    }
    let full = format!("{}{}", prefix.strip_suffix('/').unwrap_or(prefix), path);
    let mut canonical = method;
    for segment in full.split('/').skip(1) {
        canonical.push('/');
        let name = segment
            .strip_prefix(':')
            .or_else(|| segment.strip_prefix('{')?.strip_suffix('}'));
        if let Some(value) = name {
            if value.is_empty()
                || !value
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
            {
                return Err(Reason::UnknownForm);
            }
            canonical.push_str("{}");
        } else if segment.contains(['{', '}', '?', '#', '*'])
            || segment.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(Reason::UnknownForm);
        } else {
            canonical.push_str(segment);
        }
    }
    Ok(crate::sha256::hex(canonical.as_bytes())[..16].to_owned())
}
