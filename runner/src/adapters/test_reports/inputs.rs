//! Reads what a property library writes about each generated input: one JSON object on a line, in
//! the form of Hypothesis (`HYPOTHESIS_EXPERIMENTAL_OBSERVABILITY`), which other libraries can
//! write too.
//!
//! `{"type": "test_case", "property": "tests/test_a.py::test_b", "status": "passed", ...}`. The
//! status is `passed`, `failed` or `gave_up`, and the last one is an input that was discarded.
//! After its inputs each property has one line with the type `info` and the title
//! `Hypothesis Statistics`. A library that does not write each input gives the totals there:
//! `{"type": "info", "property": "p", "used": 900, "discarded": 3, "labels": {"empty": 41}}`.

use std::collections::BTreeMap;

use serde_json::Value;

use super::{Fact, Seen};
use crate::engine::answer::Reason;

/// How an item that is a property starts.
const PROPERTY: &str = "property:";

/// The inputs of one property.
#[derive(Debug, Default)]
struct Inputs {
    used: u32,
    discarded: u32,
    /// The last failing input: the library makes it smaller step by step.
    failing: Option<String>,
    labels: BTreeMap<String, u32>,
    has_ended: bool,
}

/// What `row` needs of each property.
///
/// A cut between two lines does not show. So a property counts only with its closing line, and the
/// request says which properties there must be.
pub(super) fn read(row: &str, text: &str) -> Result<Seen, Reason> {
    let mut seen = Seen {
        names: Some(PROPERTY),
        ..Seen::default()
    };
    for (name, inputs) in properties(text)? {
        let fault = if !inputs.has_ended {
            Some(Reason::ReportCut)
        } else if inputs.used == 0 {
            // Nothing was tried.
            Some(Reason::Undefined)
        } else {
            None
        };
        let count = |own: String, unit, value: u32| Fact {
            name: own,
            unit: Some(unit),
            value: f64::from(value),
            ..Fact::default()
        };
        if row == "broken-properties" {
            seen.facts.push(count(name.clone(), "used", inputs.used));
            seen.facts.extend(inputs.failing.map(|input| Fact {
                name: name.clone(),
                words: format!("it fails for {input}"),
                value: 1.0,
                ..Fact::default()
            }));
        } else if fault.is_none() && row == "generator-discard-share" {
            let all = inputs.used.saturating_add(inputs.discarded);
            seen.facts
                .push(count(name.clone(), "discarded", inputs.discarded));
            seen.facts.push(count(name.clone(), "all", all));
        } else if fault.is_none() {
            seen.facts.push(count(name.clone(), "used", inputs.used));
            let labels = inputs.labels.into_iter();
            seen.facts.extend(
                labels.map(|(label, times)| count(format!("{name}#{label}"), "label", times)),
            );
        }
        seen.items.push((format!("{PROPERTY}{name}"), fault));
    }
    Ok(seen)
}

fn properties(text: &str) -> Result<BTreeMap<String, Inputs>, Reason> {
    let mut found: BTreeMap<String, Inputs> = BTreeMap::new();
    for line in text.lines().filter(|line| !line.trim().is_empty()) {
        let line: Value = serde_json::from_str(line).map_err(|_error| Reason::ReportCut)?;
        let word = |key: &str| line.get(key).and_then(Value::as_str);
        let property = word("property").ok_or(Reason::UnknownForm)?;
        let inputs = found.entry(property.to_owned()).or_default();
        match word("type").ok_or(Reason::UnknownForm)? {
            "test_case" => add(inputs, &line, word("status"))?,
            "info" => end(inputs, &line, word("title"))?,
            // Alerts and errors of the library say nothing about an input.
            _ => {}
        }
    }
    if found.is_empty() {
        return Err(Reason::ReportCut);
    }
    Ok(found)
}

/// The closing line. Its totals must fit the inputs that were written, if there are any.
fn end(inputs: &mut Inputs, line: &Value, title: Option<&str>) -> Result<(), Reason> {
    let number = |value: Option<&Value>| {
        let number = value.and_then(Value::as_u64);
        number.and_then(|number| u32::try_from(number).ok())
    };
    let Some(used) = number(line.get("used")) else {
        inputs.has_ended |= title == Some("Hypothesis Statistics");
        return Ok(());
    };
    let discarded = number(line.get("discarded")).ok_or(Reason::UnknownForm)?;
    if inputs.used == 0 && inputs.discarded == 0 {
        (inputs.used, inputs.discarded) = (used, discarded);
        let labels = line.get("labels").and_then(Value::as_object);
        for (label, times) in labels.into_iter().flatten() {
            let times = number(Some(times)).filter(|times| *times <= used);
            inputs
                .labels
                .insert(label.clone(), times.ok_or(Reason::UnknownForm)?);
        }
    } else if (used, discarded) != (inputs.used, inputs.discarded) {
        return Err(Reason::ReportCut);
    }
    inputs.has_ended = true;
    Ok(())
}

fn add(inputs: &mut Inputs, line: &Value, status: Option<&str>) -> Result<(), Reason> {
    match status {
        Some("passed") => {}
        Some("failed") => {
            let input = line.get("representation").and_then(Value::as_str);
            let first = input.and_then(|input| input.lines().next());
            inputs.failing = Some(first.unwrap_or("an input").to_owned());
        }
        Some("gave_up") => {
            inputs.discarded = inputs.discarded.saturating_add(1);
            return Ok(());
        }
        _ => return Err(Reason::UnknownForm),
    }
    inputs.used = inputs.used.saturating_add(1);
    let labels = line.get("features").and_then(Value::as_object);
    for label in labels.into_iter().flat_map(serde_json::Map::keys) {
        let times = inputs.labels.entry(label.clone()).or_default();
        *times = times.saturating_add(1);
    }
    Ok(())
}
