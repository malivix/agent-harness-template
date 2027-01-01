//! Revision-bound observations of project inputs and repeated setup.
use super::{BAD, BTreeMap, Deserialize, EvidenceFact, Path, Reason, Records, digest, grouped};
use crate::config::declared::BuildInput;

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
    Drift {
        context_sha256: String,
        observed: u64,
        until: u64,
        listed: bool,
        changes: Vec<String>,
    },
    Plan {
        context_sha256: String,
        changes: Vec<String>,
    },
    Setup {
        image_sha256: String,
        counts: [usize; 2],
        changes: Vec<String>,
    },
    Reads {
        used: Vec<String>,
    },
    Omission {
        used: Vec<String>,
        unchanged: Vec<String>,
    },
}

impl Observation {
    pub(crate) fn items(&self) -> &[String] {
        match self {
            Self::Drift { changes, .. }
            | Self::Setup { changes, .. }
            | Self::Plan { changes, .. } => changes,
            Self::Reads { used } | Self::Omission { used, .. } => used,
        }
    }
    pub(crate) fn compatible(&self, other: &Self) -> bool {
        match (self, other) {
            (
                Self::Drift {
                    context_sha256: a, ..
                },
                Self::Drift {
                    context_sha256: b, ..
                },
            )
            | (
                Self::Plan {
                    context_sha256: a, ..
                },
                Self::Plan {
                    context_sha256: b, ..
                },
            )
            | (
                Self::Setup {
                    image_sha256: a, ..
                },
                Self::Setup {
                    image_sha256: b, ..
                },
            ) => a == b,
            _ => std::mem::discriminant(self) == std::mem::discriminant(other),
        }
    }
    pub(crate) fn valid(&self, unit: &str) -> bool {
        if let Self::Drift {
            context_sha256,
            observed,
            until,
            ..
        } = self
        {
            return unit == "drift"
                && digest(context_sha256)
                && current(*observed, *until)
                && valid_drift(self);
        }
        if let Self::Plan {
            context_sha256,
            changes,
        } = self
        {
            return unit == "plans" && digest(context_sha256) && valid_plan(changes);
        }
        if let Self::Setup {
            image_sha256,
            counts,
            changes,
        } = self
        {
            return unit == "setup" && digest(image_sha256) && valid_changes(*counts, changes);
        }
        if unit != "inputs" || !BuildInput::paths(self.items()) {
            return false;
        }
        match self {
            Self::Drift { .. } | Self::Setup { .. } | Self::Plan { .. } => false,
            Self::Reads { .. } => true,
            Self::Omission { used, unchanged } => {
                (1..=8192).contains(&(used.len() + unchanged.len()))
                    && BuildInput::paths(unchanged)
                    && unchanged.iter().all(|p| used.binary_search(p).is_err())
            }
        }
    }
}

fn valid_plan(changes: &[String]) -> bool {
    let mut seen = std::collections::BTreeSet::new();
    changes.len() <= 8192
        && changes.windows(2).all(|p| p[0] < p[1])
        && changes.iter().all(|change| {
            let Some((action, subject)) = change.split_once(':') else {
                return false;
            };
            let Some((kind, item)) = subject.split_once(':') else {
                return false;
            };
            matches!(
                action,
                "delete" | "replace" | "approved-delete" | "approved-replace"
            ) && crate::config::declared::Plan::valid_kind(kind)
                && digest(item)
                && seen.insert(item)
        })
}

fn valid_changes([first, second]: [usize; 2], changes: &[String]) -> bool {
    if first > 8192
        || second > 8192
        || changes.len() > 8192
        || changes.windows(2).any(|p| p[0] >= p[1])
    {
        return false;
    }
    let mut names = std::collections::BTreeSet::new();
    let mut before = std::collections::BTreeSet::new();
    let mut after = std::collections::BTreeSet::new();
    let (mut added, mut removed, mut changed) = (0, 0, 0);
    for key in changes {
        let Some((action, name)) = key.split_once(':') else {
            return false;
        };
        match action {
            "restart" if BuildInput::valid_step(name) => continue,
            "added" => added += 1,
            "removed" => removed += 1,
            "changed" => changed += 1,
            _ => return false,
        }
        if action != "added" {
            before.insert(name);
        }
        if action != "removed" {
            after.insert(name);
        }
        if !BuildInput::path(name) || !names.insert(name) {
            return false;
        }
    }
    let consistent = |files: &std::collections::BTreeSet<&str>| {
        files.iter().all(|path| {
            path.match_indices('/')
                .all(|(index, _)| !files.contains(&path[..index]))
        })
    };
    consistent(&before)
        && consistent(&after)
        && first + added == second + removed
        && changed + removed <= first
        && first + added <= 8192
}

fn compare(
    unit: &str,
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
            || !check.observation.compatible(&current.observation)
        {
            return Err(Reason::UnclearLink);
        }
        if !check.observation.valid(unit) {
            return Err(BAD);
        }
        observations.push(&check.observation);
    }
    serde_json::to_string(&observations).map_err(|_error| BAD)
}

pub(super) fn load(root: &Path, head: &str, bases: &[String]) -> Result<Records<String>, Reason> {
    read(root, head, bases, "inputs", "build-inputs/1")
}
pub(super) fn setup(root: &Path, head: &str, bases: &[String]) -> Result<Records<String>, Reason> {
    read(root, head, bases, "setup", "setup-runs/1")
}
pub(super) fn plans(root: &Path, head: &str, bases: &[String]) -> Result<Records<String>, Reason> {
    read(root, head, bases, "plans", "plan-changes/1")
}
fn read(
    root: &Path,
    head: &str,
    bases: &[String],
    unit: &str,
    producer: &str,
) -> Result<Records<String>, Reason> {
    let (prior, checks) = super::checked::<Check>(root, unit, producer, head, bases)?;
    grouped(
        head,
        &prior,
        checks,
        |c| (&c.revision, &c.step),
        |checks| compare(unit, head, bases, checks),
    )
}
pub(in crate::adapters) fn encode<T: AsRef<str>>(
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
        unit: Some(
            match row {
                "setup-idempotence" => "setup",
                "destroyed-stateful-parts" => "plans",
                "infrastructure-drift" => "drift",
                "undeclared-build-inputs" => "inputs",
                _ => "named",
            }
            .into(),
        ),
        text: Some(text.into()),
        base: None,
        path: None,
        line: None,
        tries: None,
    })
}

pub(super) fn drift(root: &Path, head: &str, bases: &[String]) -> Result<Records<String>, Reason> {
    read(root, head, bases, "drift", "refresh/1")
}

fn current(observed: u64, until: u64) -> bool {
    use std::time::{SystemTime, UNIX_EPOCH};
    observed > 0
        && until <= 253_402_300_799
        && SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .is_ok_and(|now| (observed..until).contains(&now.as_secs()))
}
fn valid_drift(obs: &Observation) -> bool {
    let Observation::Drift {
        listed, changes, ..
    } = obs
    else {
        return false;
    };
    let mut seen = std::collections::BTreeSet::new();
    if changes.len() > 8192 || changes.windows(2).any(|p| p[0] >= p[1]) {
        return false;
    }
    for change in changes {
        let mut parts = change
            .strip_prefix("ticketed-")
            .unwrap_or(change)
            .split(':');
        let (Some(action), Some(kind), Some(item)) = (parts.next(), parts.next(), parts.next())
        else {
            return false;
        };
        if !crate::config::declared::Plan::valid_kind(kind) || !digest(item) || !seen.insert(item) {
            return false;
        }
        match action {
            "unmanaged" if *listed => {}
            "removed" => {}
            "changed" => {
                let Some(fields) = parts.next() else {
                    return false;
                };
                let mut last = "";
                for (n, field) in fields.split(',').enumerate() {
                    if n >= 8192 || !digest(field) || field <= last {
                        return false;
                    }
                    last = field;
                }
            }
            _ => return false,
        }
        if parts.next().is_some() {
            return false;
        }
    }
    true
}
