//! Read isolated page recordings. No site or script runs in the adapter.
use super::{EvidenceFact, records};
use crate::engine::answer::Reason;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
mod actions;
mod controls;
mod flash;
mod lighthouse;
mod pixels;
mod targets;
mod vitals;

pub(super) const ADAPTER: records::InventoryReader = records::InventoryReader {
    name: "browser",
    read,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Snapshot<T> {
    revision: String,
    complete: bool,
    browser: String,
    viewport: [u16; 2],
    scale: u8,
    states: Vec<Capture<T>>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Capture<T> {
    state: String,
    settled: bool,
    observation: T,
}

#[derive(Serialize, Deserialize)]
pub(crate) struct PageResult {
    pub(crate) label: String,
    pub(crate) now: f64,
    pub(crate) earlier: Vec<f64>,
    pub(crate) note: String,
}
impl PageResult {
    fn binary(label: &str, now: f64, old: impl Iterator<Item = bool>, note: &str) -> Self {
        Self {
            label: label.into(),
            now,
            earlier: old.map(f64::from).collect(),
            note: note.into(),
        }
    }
}
trait Recording: serde::de::DeserializeOwned {
    fn compare(&self, bases: &[&Self]) -> Result<Vec<PageResult>, Reason>;
}
impl<T> Snapshot<T> {
    fn index(&self, head: &Self) -> Result<BTreeMap<&str, &T>, Reason> {
        if !self.complete || self.states.is_empty() || self.states.len() > 128 {
            return Err(Reason::ReportCut);
        }
        if !records::label(&self.browser)
            || self.viewport.contains(&0)
            || self.scale == 0
            || self.browser != head.browser
            || self.viewport != head.viewport
            || self.scale != head.scale
            || self.states.len() != head.states.len()
        {
            return Err(Reason::UnclearLink);
        }
        let mut index = BTreeMap::new();
        for state in &self.states {
            if !state.settled
                || !records::label(&state.state)
                || index
                    .insert(state.state.as_str(), &state.observation)
                    .is_some()
            {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(index)
    }
}
fn compare<T: Recording>(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (head, old) = records::snapshots::<Snapshot<T>>(text, tree, bases, |s| &s.revision)?;
    let history = old
        .iter()
        .map(|s| s.index(&head))
        .collect::<Result<Vec<_>, _>>()?;
    let mut facts = Vec::new();
    let mut total = 0;
    for (name, current) in head.index(&head)? {
        let prior = history
            .iter()
            .map(|states| states.get(name).copied().ok_or(Reason::UnclearLink))
            .collect::<Result<Vec<_>, _>>()?;
        let metrics = current.compare(&prior)?;
        total += metrics.len();
        if total > 4096 {
            return Err(Reason::TooLarge);
        }
        let identity = if row == "lighthouse-score" {
            let [w, h] = head.viewport;
            format!("{name} / {} {w}x{h}@{}", head.browser, head.scale)
        } else {
            name.to_owned()
        };
        facts.push(EvidenceFact {
            row: row.into(),
            item: item.into(),
            unit: None,
            name: Some(identity),
            // This fact represents one settled state on each side. Individual
            // measures and the ordered readings for all bases are in the payload.
            value: 1.0,
            base: (bases.len() == 1).then_some(1.0),
            text: Some(serde_json::to_string(&metrics).map_err(|_error| Reason::UnknownForm)?),
            line: None,
            path: None,
            tries: None,
        });
    }
    Ok(facts)
}
fn read(
    row: &str,
    path: &Path,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let text = records::experiment_text(path)?;
    match row {
        "target-size" => compare::<targets::Targets>(row, &text, item, tree, bases),
        "web-vitals" => compare::<vitals::Vitals>(row, &text, item, tree, bases),
        "lighthouse-score" => compare::<lighthouse::Report>(row, &text, item, tree, bases),
        "flashing" => compare::<flash::Frames>(row, &text, item, tree, bases),
        "visual-difference" => compare::<pixels::Image>(row, &text, item, tree, bases),
        "keystroke-model" => compare::<actions::Script>(row, &text, item, tree, bases),
        "new-accessibility-findings" => compare::<controls::Audit>(row, &text, item, tree, bases),
        "keyboard-tasks" => compare::<controls::Keys>(row, &text, item, tree, bases),
        _ => Err(Reason::NotBuilt),
    }
}
