//! Only record counts and a control result. No marker or record contents.
use super::{EvidenceFact, Reason, records};
use crate::config::declared::service_label;
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Run {
    revision: String,
    created: bool,
    erased: bool,
    count: usize,
    stores: Vec<Read>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    name: String,
    before: Option<u32>,
    after: Option<u32>,
    control: bool,
}

pub(super) fn read(text: &str, item: &str, tree: &str) -> Result<Vec<EvidenceFact>, Reason> {
    let data: records::Report<Run> =
        serde_json::from_str(text).map_err(|_error| Reason::UnknownForm)?;
    let run = data.head;
    records::validate(
        data.format,
        &data.producer,
        &data.version,
        &run.revision,
        tree,
    )?;
    if !data.complete
        || !data.bases.is_empty()
        || !run.created
        || !run.erased
        || run.count == 0
        || run.stores.len() != run.count
    {
        return Err(Reason::ReportCut);
    }
    let mut names = BTreeSet::new();
    let mut facts = Vec::new();
    for store in &run.stores {
        if !service_label(&store.name) || !names.insert(&store.name) {
            return Err(Reason::UnclearLink);
        }
        let counts = (store.before, store.after, store.control);
        facts.push(EvidenceFact {
            row: "erasure-completeness".into(),
            item: item.into(),
            name: Some(store.name.clone()),
            path: None,
            line: None,
            unit: None,
            base: None,
            tries: None,
            value: f64::from(store.after.unwrap_or_default()),
            text: Some(serde_json::to_string(&counts).map_err(|_error| Reason::UnknownForm)?),
        });
    }
    Ok(facts)
}
