//! Account for every requested package once, including explicit gaps.
use super::MeasureId;
use crate::adapters::{Evidence, EvidenceFact, LeftOut};
use crate::engine::answer::Reason;
use std::collections::{HashMap, HashSet};

pub(super) fn read<'a, T>(
    report: &'a Evidence,
    row: MeasureId,
    items: &[String],
    missing: Reason,
    mut parse: impl FnMut(&'a str, &'a EvidenceFact) -> Result<T, Reason>,
) -> Result<HashMap<&'a str, Result<T, Reason>>, Reason> {
    let bad = Reason::UnknownForm;
    let done = report.done.get(row.0).map_or(&[][..], Vec::as_slice);
    let probe = report.request.is_empty() && report.tree.is_empty() && done.len() == 1;
    let mut pending: HashSet<_> = done.iter().map(String::as_str).collect();
    if pending.len() != done.len()
        || !report.complete
        || report
            .more_items
            .get(row.0)
            .is_some_and(|more| !more.is_empty())
    {
        return Err(bad);
    }
    let mut expected: HashSet<_> = items.iter().map(String::as_str).collect();
    let mut result = HashMap::new();
    for left in report.left_out_of(row.0) {
        if left.item == LeftOut::WHOLE_ROW {
            return Err(left.reason());
        }
        if !expected.remove(left.item.as_str()) {
            return Err(bad);
        }
        result.insert(left.item.as_str(), Err(left.reason()));
    }
    for fact in report.facts_of(row.0) {
        let key = fact.name.as_deref().ok_or(bad)?;
        // A probe names its fixture once even when it supplies several packages.
        let valid = if probe {
            fact.item == done[0]
        } else {
            fact.item == key && pending.remove(key)
        };
        if !valid || !expected.remove(key) {
            return Err(bad);
        }
        result.insert(key, Ok(parse(key, fact)?));
    }
    if (!probe && !pending.is_empty()) || !expected.is_empty() {
        return Err(missing);
    }
    Ok(result)
}
