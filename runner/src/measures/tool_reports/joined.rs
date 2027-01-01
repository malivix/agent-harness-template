//! From the facts of an adapter to answers. The unit `test_reports` uses it too.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use super::{Answers, MeasureId, View};
use crate::adapters::{Evidence, EvidenceFact};
use crate::engine::answer::{
    Amount, BaseMatch, BaseValue, Finding, Gap, LineRange, Place, Reason, Rests, Sides, Value,
};

/// The evidence for a row that is due. It says how many items were looked at and names those that
/// were not. Without evidence the row is unknown.
pub(in super::super) fn evidence<'a>(
    view: &View<'a>,
    answers: &mut Answers<'_>,
    row: MeasureId,
    adapter: &str,
) -> Option<&'a Evidence> {
    if !answers.is_due(row) {
        return None;
    }
    match view.evidence(adapter) {
        Ok(evidence) => {
            let done = evidence.done.get(row.0).map_or(0, Vec::len);
            answers.looked(row, done as u64);
            for item in evidence.left_out_of(row.0) {
                answers.unknown(row, gap(&item.item, item.reason()));
            }
            Some(evidence)
        }
        Err(reason) => {
            answers.unknown(row, Gap::whole(reason));
            None
        }
    }
}

/// A gap that names its item, so that people see what is missing. For a report that is its path.
pub(in super::super) fn gap(item: &str, reason: Reason) -> Gap {
    let name = item.strip_prefix("report:").unwrap_or(item);
    if name == crate::adapters::LeftOut::WHOLE_ROW {
        return Gap::whole(reason);
    }
    Gap::file(&Arc::from(Path::new(name)), reason)
}

/// The number as a count, when it is one.
pub(in super::super) fn whole_number(value: f64) -> Option<u64> {
    if value.fract() == 0.0 && (0.0..9e15).contains(&value) {
        format!("{:.0}", value.abs()).parse().ok()
    } else {
        None
    }
}

/// Where a fact stands.
pub(in super::super) fn place_of(fact: &EvidenceFact) -> Place {
    let line = fact.line.filter(|line| *line > 0);
    let place = Place {
        path: fact.path.as_deref().map(|path| Arc::from(Path::new(path))),
        lines: line.map(LineRange::one),
        name: None,
    };
    match &fact.name {
        Some(name) => place.named(name),
        None => place,
    }
}

/// Each fact is a finding with its count. It is new when there are more of it than at the base.
pub(in super::super) fn findings(
    view: &View<'_>,
    answers: &mut Answers<'_>,
    row: MeasureId,
    adapter: &str,
) {
    let Some(evidence) = evidence(view, answers, row, adapter) else {
        return;
    };
    // A fact with a unit is a number beside the findings.
    let facts = evidence.facts_of(row.0).filter(|fact| fact.unit.is_none());
    for fact in facts {
        match finding(fact) {
            Some(own) if own.sides.head == Value::count(0) => {}
            Some(own) => answers.finding(row, own),
            None => answers.unknown(row, gap(&fact.item, Reason::UnknownForm)),
        }
    }
}

/// The finding of a fact, or `None` when a number of it is no count.
fn finding(fact: &EvidenceFact) -> Option<Finding> {
    let head = whole_number(fact.value)?;
    let place = place_of(fact);
    let at_base = match fact.base {
        Some(base) if head > whole_number(base)? => BaseMatch::NotThere,
        Some(_) => BaseMatch::There,
        None => BaseMatch::NotKnown(place.gap(Reason::NoBaseReport)),
    };
    let mut text = fact
        .text
        .clone()
        .unwrap_or_else(|| "seen in the report".to_owned());
    if head > 1 {
        let before = fact.base.and_then(whole_number);
        let before = before.map_or_default(|before| format!(", {before} at the merge base"));
        text = format!("{text} ({head} times{before})");
    }
    let mut finding = Finding::new(place, text);
    finding.sides = Sides::head(Value::count(head));
    finding.at_base = vec![at_base];
    Some(finding)
}

/// A share: the fact with the unit `unit` of the one with the unit `all`, for each name.
pub(in super::super) fn shares(
    view: &View<'_>,
    answers: &mut Answers<'_>,
    row: MeasureId,
    adapter: &str,
    unit: &str,
) {
    let Some(evidence) = evidence(view, answers, row, adapter) else {
        return;
    };
    let mut pairs: BTreeMap<_, [Option<&EvidenceFact>; 2]> = BTreeMap::new();
    for fact in evidence.facts_of(row.0) {
        let pair = pairs.entry((&fact.item, fact.name.as_deref())).or_default();
        match fact.unit.as_deref() {
            Some(own) if own == unit => pair[0] = Some(fact),
            Some("all") => pair[1] = Some(fact),
            _ => answers.unknown(row, gap(&fact.item, Reason::UnknownForm)),
        }
    }
    for ((item, _), pair) in pairs {
        let [Some(part), Some(all)] = pair else {
            answers.unknown(row, gap(item, Reason::UnknownForm));
            continue;
        };
        let Some(head) = share(part.value, all.value) else {
            answers.unknown(row, gap(item, Reason::Undefined));
            continue;
        };
        let base = match part.base.zip(all.base) {
            // Both are 0 when the report of the base does not know the name.
            Some((part, all)) if part == 0.0 && all == 0.0 => BaseValue::Absent,
            Some((part, all)) => {
                share(part, all).map_or(BaseValue::Unknown(Reason::Undefined), BaseValue::same)
            }
            None => BaseValue::Unknown(Reason::NoBaseReport),
        };
        let sides = Sides {
            head,
            bases: vec![base],
        };
        answers.value(row, place_of(part), sides, Rests::OnPlace);
    }
}

fn share(part: f64, whole: f64) -> Option<Value> {
    let amount = Amount::Share {
        part: whole_number(part)?,
        whole: whole_number(whole)?,
    };
    amount.is_defined().then(|| Value::exact(amount))
}

/// Reserve a pass over all the records before grouping them by test.
pub(in super::super) fn for_grouping<'a>(
    view: &View<'a>,
    answers: &mut Answers<'_>,
    row: MeasureId,
    adapter: &str,
) -> Result<Option<&'a Evidence>, Reason> {
    let report = evidence(view, answers, row, adapter);
    if let Some(data) = report {
        view.work().draw(data.facts.len() as u64)?;
    }
    Ok(report)
}
