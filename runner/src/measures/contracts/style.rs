//! Conventions for new operations, and a separate description of each interface.
use super::{Answers, Contract, MeasureId, Reason, SideSet, View, documents};
use crate::engine::answer::{BaseMatch, Finding, LineRange, Place, Rests, Sides, Value};
use crate::formats::ContractOperation;
use std::collections::{BTreeMap, HashSet};

pub(super) const RULES: MeasureId = MeasureId("rest-design-rules");
pub(super) const LEVEL: MeasureId = MeasureId("richardson-level");

type Key<'a> = (&'a str, String);

fn operations<'a>(
    view: &View<'_>,
    spec: &'a Contract,
) -> Result<BTreeMap<Key<'a>, &'a ContractOperation>, Reason> {
    let mut list = BTreeMap::new();
    for op in &spec.operations {
        view.work()
            .draw((op.input.len() + op.outputs.len() + op.name.len() + 1) as u64)?;
        if op.name.starts_with("webhook ") {
            continue;
        }
        if op.outputs.is_empty() {
            return Err(Reason::UnknownForm);
        }
        let (method, path) = op.name.split_once(' ').ok_or(Reason::UnknownForm)?;
        if !path.starts_with('/') {
            return Err(Reason::UnknownForm);
        }
        let normalized = path
            .split('/')
            .map(|s| {
                if s.starts_with('{') && s.ends_with('}') {
                    "{}"
                } else {
                    s
                }
            })
            .collect::<Vec<_>>()
            .join("/");
        if list.insert((method, normalized), op).is_some() {
            return Err(Reason::UnknownForm);
        }
    }
    Ok(list)
}

pub(super) fn conventions(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let bases = view.base_formats()?;
    let change = view.change()?;
    view.work().draw(change.files.len() as u64)?;
    let moves: BTreeMap<_, _> = change
        .files
        .iter()
        .filter_map(|file| Some((file.path.as_ref(), file.old_path.as_deref()?)))
        .collect();
    let mut earlier = Vec::new();
    for (i, input) in bases.iter().enumerate() {
        let side = SideSet::base(i);
        let mut known = BTreeMap::new();
        for spec in documents(view, out, RULES, input, side)? {
            known.insert(spec.path.as_ref(), operations(view, spec)?);
        }
        earlier.push((view.indexed_files(side), known));
    }
    for spec in documents(view, out, RULES, view.formats()?, SideSet::HEAD)? {
        let prior = moves.get(spec.path.as_ref()).copied().unwrap_or(&spec.path);
        if earlier.is_empty()
            || (prior != spec.path.as_ref() && earlier.len() != 1)
            || earlier
                .iter()
                .any(|(files, known)| files.contains_key(prior) && !known.contains_key(prior))
        {
            out.unknown(RULES, super::Gap::file(&spec.path, Reason::PartUnread));
            continue;
        }
        let current = operations(view, spec)?;
        out.looked(RULES, current.len() as u64);
        for (key, op) in current {
            if earlier
                .iter()
                .any(|(_, b)| b.get(prior).is_some_and(|known| known.contains_key(&key)))
            {
                continue;
            }
            let (method, path) = &key;
            let place = Place::lines(&spec.path, LineRange::one(op.line));
            for (label, reason) in violations(method, path, op) {
                let mut finding = Finding::new(place.clone().named(label), reason);
                finding.at_base = vec![BaseMatch::NotThere; earlier.len()];
                out.finding(RULES, finding);
            }
        }
    }
    Ok(())
}

fn violations(
    method: &str,
    path: &str,
    op: &ContractOperation,
) -> Vec<(&'static str, &'static str)> {
    let mut items = Vec::new();
    if path.split('/').any(verb) {
        items.push((
            "action in path",
            "A new path starts a segment with a verb. Consider a resource name.",
        ));
    }
    if method == "GET" && op.input.iter().any(|p| p.name.starts_with("body ")) {
        items.push((
            "GET body",
            "A new GET declares a request body. Check whether clients can send it.",
        ));
    }
    if !op.outputs.iter().any(|(name, _)| {
        let status = name.split_whitespace().next().unwrap_or_default();
        status == "4XX"
            || status.len() == 3
                && status.starts_with('4')
                && status.bytes().all(|b| b.is_ascii_digit())
    }) {
        items.push((
            "missing 4xx",
            "The new operation has no documented 4xx response.",
        ));
    }
    items
}

fn verb(segment: &str) -> bool {
    let word = segment
        .char_indices()
        .skip(1)
        .find(|(_, c)| c.is_ascii_uppercase() || *c == '-' || *c == '_')
        .map_or(segment, |(i, _)| &segment[..i]);
    matches!(
        word.to_ascii_lowercase().as_str(),
        "add"
            | "create"
            | "delete"
            | "fetch"
            | "get"
            | "list"
            | "modify"
            | "post"
            | "put"
            | "remove"
            | "retrieve"
            | "set"
            | "update"
    )
}

pub(super) fn levels(view: &View<'_>, out: &mut Answers<'_>) -> Result<(), Reason> {
    let history = history(view)?;
    for spec in documents(view, out, LEVEL, view.formats()?, SideSet::HEAD)? {
        let current = operations(view, spec)?;
        if current.is_empty() {
            continue;
        }
        let mut paths = HashSet::new();
        let mut methods = HashSet::new();
        let mut links = false;
        for ((method, path), op) in &current {
            paths.insert(path);
            if matches!(*method, "GET" | "PATCH" | "POST" | "PUT" | "DELETE")
                && !(*method == "GET" && op.input.iter().any(|f| f.name.starts_with("body ")))
            {
                methods.insert(*method);
            }
            links |= op.outputs.iter().any(|(s, _)| {
                s.split_once(' ')
                    .is_some_and(|(_, part)| part.starts_with("link "))
            });
        }
        let level = if paths.len() < 2 {
            0
        } else if methods.len() < 2 {
            1
        } else if links {
            3
        } else {
            2
        };
        let place = Place {
            path: Some(std::sync::Arc::clone(&spec.path)),
            ..Place::project()
        };
        out.looked(LEVEL, current.len() as u64);
        let trend = spec
            .path
            .to_str()
            .and_then(|path| history.get(path))
            .map_or_else(String::new, |series| series.compare(level));
        out.explain(
            LEVEL,
            &place,
            format!(
                "Level {level} from {} paths, {} methods and {} response links.{trend}",
                paths.len(),
                methods.len(),
                if links { "declared" } else { "no" }
            ),
        );
        out.value(
            LEVEL,
            place,
            Sides::head(Value::count(u64::from(level))),
            Rests::OnPlace,
        );
    }
    Ok(())
}

#[derive(Default)]
struct Series {
    recent: Vec<f64>,
    broken: bool,
}

impl Series {
    fn compare(&self, level: u32) -> String {
        if self.broken || self.recent.len() != 20 {
            return String::new();
        }
        let mean = self.recent.iter().sum::<f64>() / 20.0;
        format!(
            " Mean of 20 earlier levels {mean:.2}, change {:+.2}.",
            f64::from(level) - mean
        )
    }
}

fn history<'a>(view: &View<'a>) -> Result<BTreeMap<&'a str, Series>, Reason> {
    let mut records = BTreeMap::<&str, Series>::new();
    let Ok(runs) = view.runs() else {
        return Ok(records);
    };
    let Ok(past) = &runs.past else {
        return Ok(records);
    };
    let Ok(values) = &past.values else {
        return Ok(records);
    };
    for run in values.iter().rev() {
        view.work().draw(run.values.len() as u64 + 1)?;
        if run.kind != "value" || run.check != "scheduled" {
            continue;
        }
        let mut seen = HashSet::new();
        for (row, path, data) in &run.values {
            if row != LEVEL.0 || path.trim() != path {
                continue;
            }
            let series = records.entry(path).or_default();
            if !seen.insert(path) {
                series.broken = true;
                continue;
            }
            if series.recent.len() == 20 {
                continue;
            }
            if data["bound"] == "exact"
                && let Some(n) = data["number"].as_f64()
                && (0.0..=3.0).contains(&n)
                && n.fract() == 0.0
            {
                series.recent.push(n);
            } else {
                series.broken = true;
            }
        }
    }
    Ok(records)
}
