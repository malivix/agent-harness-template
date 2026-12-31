//! Equality of two clean builds of the same artifact and source revision.
use super::{
    BAD, BTreeMap, Deserialize, Path, Reason, Records, Sizes, component, digest, grouped, ready,
    receipt, revisions, version,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Report {
    format: u32,
    producer: String,
    complete: bool,
    head: String,
    bases: Vec<String>,
    artifacts: Vec<Pair>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Pair {
    revision: String,
    item: String,
    compiler: String,
    version: String,
    settings_sha256: String,
    copies: [Build; 2],
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Build {
    run: u64,
    root: u64,
    user: u64,
    started_ns: u64,
    elapsed_ns: u64,
    bytes: u64,
    sha256: String,
}

impl Build {
    fn valid(&self) -> bool {
        self.run > 0
            && self.root > 0
            && self.user > 0
            && self.started_ns > 0
            && self.elapsed_ns > 0
            && (1..=1u64 << 32).contains(&self.bytes)
            && digest(&self.sha256)
    }
}

impl Pair {
    fn same(&self) -> Result<u64, Reason> {
        let [a, b] = &self.copies;
        if !self.item.contains('/')
            || self.item.len() > 512
            || !self.item.split('/').all(component)
            || !component(&self.compiler)
            || !version(&self.version, 2..=4)
            || !digest(&self.settings_sha256)
            || !a.valid()
            || !b.valid()
        {
            return Err(BAD);
        }
        // The build service assigns opaque identifiers within each pair.
        // A reuse of any condition cannot prove the declared comparison.
        if a.run == b.run || a.root == b.root || a.user == b.user || a.started_ns == b.started_ns {
            return Err(Reason::UnclearLink);
        }
        let identical = a.sha256 == b.sha256;
        if identical && a.bytes != b.bytes {
            return Err(BAD);
        }
        Ok(u64::from(identical))
    }
}

fn compare(
    head: &str,
    bases: &[String],
    records: &BTreeMap<String, Pair>,
) -> Result<Sizes, Reason> {
    let current = records.get(head).ok_or(Reason::ItemLeftOut)?;
    let now = current.same()?;
    let mut before = Vec::new();
    for base in bases {
        let old = records.get(base).ok_or(Reason::NoBaseReport)?;
        if old.settings_sha256 != current.settings_sha256
            || old.compiler != current.compiler
            || old.version != current.version
        {
            return Err(Reason::UnclearLink);
        }
        before.push(old.same()?);
    }
    Ok((now, before))
}

pub(super) fn load(root: &Path, head: &str, bases: &[String]) -> Result<Records, Reason> {
    ready(root, "repeat.pending")?;
    let report: Report = receipt(root, "repeat.json")?;
    ready(root, "repeat.pending")?;
    let prior = revisions(head, bases, &report.head, &report.bases)?;
    if report.format != 1
        || report.producer != "repeat-builds/1"
        || !report.complete
        || !(1..=8192).contains(&report.artifacts.len())
    {
        return Err(BAD);
    }
    grouped(
        head,
        &prior,
        report.artifacts,
        |pair| (&pair.revision, &pair.item),
        |items| compare(head, bases, items),
    )
}
