//! Trusted, revision-bound records of complete project reads or controlled omissions.
use super::{
    BAD, BTreeMap, Deserialize, EvidenceFact, Path, Reason, Records, digest, grouped, published,
    revisions, supported,
};
use crate::config::declared::BuildInput;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    producer: String,
    complete: bool,
    head: String,
    bases: Vec<String>,
    checks: Vec<Check>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Check {
    revision: String,
    step: String,
    settings_sha256: String,
    observation: Observation,
}

#[derive(Deserialize, serde::Serialize)]
#[serde(tag = "kind", rename_all = "lowercase", deny_unknown_fields)]
pub(crate) enum Observation {
    Reads {
        used: Vec<String>,
    },
    Omission {
        used: Vec<String>,
        unchanged: Vec<String>,
    },
}

impl Observation {
    pub(crate) fn used(&self) -> &[String] {
        match self {
            Self::Reads { used } | Self::Omission { used, .. } => used,
        }
    }
    pub(crate) fn valid(&self) -> bool {
        if !BuildInput::paths(self.used()) {
            return false;
        }
        match self {
            Self::Reads { .. } => true,
            Self::Omission { used, unchanged } => {
                (1..=8192).contains(&(used.len() + unchanged.len()))
                    && BuildInput::paths(unchanged)
                    && unchanged.iter().all(|p| used.binary_search(p).is_err())
            }
        }
    }
}

fn compare(
    head: &str,
    bases: &[String],
    records: &BTreeMap<String, Check>,
) -> Result<String, Reason> {
    let current = records.get(head).ok_or(Reason::ItemLeftOut)?;
    if !BuildInput::valid_step(&current.step) || !digest(&current.settings_sha256) {
        return Err(BAD);
    }
    let mut observations = Vec::new();
    for id in std::iter::once(head).chain(bases.iter().map(String::as_str)) {
        let check = records.get(id).ok_or(Reason::NoBaseReport)?;
        if check.settings_sha256 != current.settings_sha256
            || std::mem::discriminant(&check.observation)
                != std::mem::discriminant(&current.observation)
        {
            return Err(Reason::UnclearLink);
        }
        if !check.observation.valid() {
            return Err(BAD);
        }
        observations.push(&check.observation);
    }
    serde_json::to_string(&observations).map_err(|_error| BAD)
}

pub(super) fn load(root: &Path, head: &str, bases: &[String]) -> Result<Records<String>, Reason> {
    let report: Report = published(root, "inputs")?;
    let prior = revisions(head, bases, &report.head, &report.bases)?;
    supported(report.format, &report.producer, "build-inputs/1")?;
    if !report.complete || !(1..=40_960).contains(&report.checks.len()) {
        return Err(BAD);
    }
    grouped(
        head,
        &prior,
        report.checks,
        |c| (&c.revision, &c.step),
        |checks| compare(head, bases, checks),
    )
}
pub(super) fn encode<T: AsRef<str>>(
    row: &str,
    item: &str,
    name: &str,
    text: &T,
) -> Result<EvidenceFact, Reason> {
    let text = text.as_ref();
    if text.is_empty() {
        return Err(BAD);
    }
    Ok(EvidenceFact {
        row: row.into(),
        item: item.into(),
        name: Some(name.into()),
        value: 1.,
        unit: Some("inputs".into()),
        text: Some(text.into()),
        base: None,
        path: None,
        line: None,
        tries: None,
    })
}
