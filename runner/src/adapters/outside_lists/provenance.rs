//! Read results from the trusted offline verifier, never from the checkout.
use super::{EvidenceFact, Reason, Request, fetch::Object, project_root};
use crate::git;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
pub(super) const ROW: &str = "slsa-level";
const BAD: Reason = Reason::UnknownForm;

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    producer: String,
    complete: bool,
    date: String,
    head: String,
    bases: Vec<String>,
    artifacts: Vec<Object<Entry>>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    label: String,
    revision: String,
    state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    level: Option<u8>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    Verified(u8),
    Rejected,
    Legacy,
}
pub(crate) struct ReleaseProof {
    pub(crate) now: Status,
    pub(crate) earlier: Vec<Status>,
}

impl Report {
    fn check(&self, head: &str, bases: &[String], today: Option<&str>) -> Result<(), Reason> {
        super::check_export((self.format, self.complete, &self.date), today)?;
        if self.producer != "gh-provenance/1"
            || self.head != head
            || self.bases != bases
            || head.is_empty()
            || !(1..=4).contains(&bases.len())
            || bases.windows(2).any(|p| p[0] >= p[1])
            || !(1..=8192 * (1 + bases.len())).contains(&self.artifacts.len())
        {
            return Err(BAD);
        }
        Ok(())
    }
    fn count(&self) -> Result<f64, Reason> {
        u32::try_from(self.artifacts.len())
            .map(f64::from)
            .map_err(|_range| BAD)
    }
    fn fact(&self, item: &str) -> Result<EvidenceFact, Reason> {
        Ok(EvidenceFact {
            row: ROW.into(),
            item: item.into(),
            name: Some("release".into()),
            unit: Some("receipts".into()),
            value: self.count()?,
            text: Some(serde_json::to_string(self).map_err(|_error| BAD)?),
            base: None,
            line: None,
            path: None,
            tries: None,
        })
    }
}
impl ReleaseProof {
    pub(crate) fn read(
        fact: &EvidenceFact,
        live: Option<(&str, &[String], &str)>,
    ) -> Result<BTreeMap<String, Self>, Reason> {
        let report: Report = super::json_record(fact, "receipts")?;
        if let Some((head, bases, date)) = live {
            report.check(head, bases, Some(date))?;
        } else {
            report.check("head", &report.bases, None)?;
        }
        if fact.value.to_bits() != report.count()?.to_bits() {
            return Err(BAD);
        }
        let mut revisions = BTreeSet::from([report.head.as_str()]);
        revisions.extend(report.bases.iter().map(String::as_str));
        let mut items = BTreeMap::new();
        for Object(entry) in report.artifacts {
            let status = match (entry.state.as_str(), entry.level) {
                ("legacy", None) if entry.revision != report.head => Status::Legacy,
                ("verified", Some(n @ 0..=3)) => Status::Verified(n),
                ("rejected", None) => Status::Rejected,
                _ => return Err(BAD),
            };
            let rows = items.entry(entry.label).or_insert_with(BTreeMap::new);
            if !revisions.contains(entry.revision.as_str())
                || rows.insert(entry.revision, status).is_some()
            {
                return Err(Reason::UnclearLink);
            }
        }
        let mut results = BTreeMap::new();
        for (name, rows) in items {
            if rows.len() != revisions.len() {
                return Err(Reason::ItemLeftOut);
            }
            let now = rows[&report.head];
            let earlier = report.bases.iter().map(|base| rows[base]).collect();
            results.insert(name, Self { now, earlier });
        }
        Ok(results)
    }
}

fn open(folder: &Path) -> Result<Report, Reason> {
    let Object(report) = super::super::builds::published(folder, "provenance")?;
    Ok(report)
}
pub(super) fn example(root: &Path, item: &str) -> Result<EvidenceFact, Reason> {
    let report = open(&root.join("example"))?;
    report.check("head", &report.bases, None)?;
    report.fact(item)
}
pub(super) fn load(req: &Request, item: &str, today: &str) -> Result<EvidenceFact, Reason> {
    if item != "release" {
        return Err(BAD);
    }
    let root = project_root(req);
    if req.tree.is_empty() && root == Path::new(&req.folder) {
        return example(root, item);
    }
    if !git::is_checkout_root(root).unwrap_or(false) {
        return Err(Reason::OtherTree);
    }
    let (Some(head), true) = git::head_and_clean(root).map_err(|_fault| Reason::Unreadable)? else {
        return Err(Reason::OtherTree);
    };
    let dir = git::own_dir(root)
        .map_err(|_error| Reason::Unreadable)?
        .join("harness");
    if !dir.symlink_metadata().is_ok_and(|info| info.is_dir()) {
        return Err(Reason::NotRecorded);
    }
    let report = open(&dir.join("builds"))?;
    report.check(&head, &req.bases, Some(today))?;
    report.fact(item)
}
