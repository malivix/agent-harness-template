//! Read per-target compiler receipts from a trusted build service.
use super::{BAD, BTreeMap, Deserialize, Path, Reason, Records, Sizes, receipt, revisions};
use crate::config::declared::BuildTarget;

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
    build: BuildTarget,
    compiler: String,
    version: String,
    settings_sha256: String,
    outcome: Status,
}
#[derive(Deserialize)]
#[serde(rename_all = "lowercase")]
enum Status {
    Passed,
    Failed,
    Unavailable,
    Error,
}

impl Check {
    fn failed(&self) -> Result<u64, Reason> {
        match self.outcome {
            Status::Unavailable => return Err(Reason::ToolAbsent),
            Status::Error => return Err(Reason::ToolFailed),
            Status::Passed | Status::Failed => {}
        }
        let mut parts = self.version.split('.');
        if self.build.compiler() != Some(self.compiler.as_str())
            || !(2..=3).contains(&parts.clone().count())
            || !parts.all(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            || self.settings_sha256.len() != 64
            || !self
                .settings_sha256
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
        {
            return Err(BAD);
        }
        Ok(u64::from(matches!(self.outcome, Status::Failed)))
    }
}

fn compare(
    head: &str,
    bases: &[String],
    checks: &BTreeMap<String, Check>,
) -> Result<Sizes, Reason> {
    let current = checks.get(head).ok_or(Reason::ItemLeftOut)?;
    let now = current.failed()?;
    let mut before = Vec::new();
    for base in bases {
        // A missing comparison does not erase the head compiler result.
        let Some(old) = checks.get(base) else {
            before.push(2);
            continue;
        };
        let code = match old.failed() {
            Err(Reason::ToolAbsent) => 3,
            Err(Reason::ToolFailed) => 4,
            Err(why) => return Err(why),
            Ok(_)
                if old.settings_sha256 != current.settings_sha256
                    || old.version != current.version =>
            {
                5
            }
            Ok(status) => status,
        };
        before.push(code);
    }
    Ok((now, before))
}

pub(super) fn load(root: &Path, head: &str, bases: &[String]) -> Result<Records, Reason> {
    super::ready(root, "targets.pending")?;
    let report: Report = receipt(root, "targets.json")?;
    super::ready(root, "targets.pending")?;
    let prior = revisions(head, bases, &report.head, &report.bases)?;
    if report.format != 1
        || report.producer != "target-builds/1"
        || !report.complete
        || !(1..=40_960).contains(&report.checks.len())
    {
        return Err(BAD);
    }
    let mut items = BTreeMap::new();
    for check in report.checks {
        if check.revision != head && !prior.contains(check.revision.as_str()) {
            return Err(Reason::OtherTree);
        }
        let key = check.build.key().ok_or(BAD)?;
        let group = items.entry(key).or_insert_with(BTreeMap::new);
        if group.insert(check.revision.clone(), check).is_some() {
            return Err(BAD);
        }
    }
    Ok(items
        .into_iter()
        .map(|(key, checks)| (key, compare(head, bases, &checks)))
        .collect())
}

#[cfg(test)]
mod tests;
