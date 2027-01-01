//! In-process failure observations. No addresses, request or response data.
use super::{EvidenceFact, Reason, records};
use crate::config::declared::service_label;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Fault {
    Timeout,
    Refused,
    Server,
    Body,
}
impl Fault {
    pub(crate) const ALL: [Self; 4] = [Self::Timeout, Self::Refused, Self::Server, Self::Body];
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Timeout => "timeout",
            Self::Refused => "refused",
            Self::Server => "server",
            Self::Body => "body",
        }
    }
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
enum Assertion {
    Passed,
    Failed,
    Missing,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Monitor {
    pub(crate) elapsed_ms: u32,
    pub(crate) retried: bool,
    pub(crate) valid: Option<bool>,
    pub(crate) complete: bool,
    pub(crate) metric: String,
    pub(crate) points: Vec<[u32; 2]>,
    pub(crate) alerts: Vec<(String, u32)>,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Attempt {
    pub(crate) from: String,
    pub(crate) to: String,
    pub(crate) fault: Fault,
    injected: bool,
    hits: u32,
    assertion: Assertion,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) monitor: Option<Monitor>,
}
impl Attempt {
    pub(crate) fn reached(&self) -> bool {
        self.injected && self.hits > 0
    }
    pub(crate) fn covered(&self) -> bool {
        self.reached() && matches!(self.assertion, Assertion::Passed)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Blocked {
    pub(crate) entry: String,
    pub(crate) from: String,
    pub(crate) to: String,
    healthy: bool,
    disabled: bool,
    hits: u32,
    valid: Option<bool>,
}
impl Blocked {
    pub(crate) fn failure(&self) -> Option<bool> {
        (self.healthy && self.disabled && self.hits > 0).then_some(!self.valid?)
    }
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DependencyRun {
    revision: String,
    complete: bool,
    ready: bool,
    count: usize,
    seed: u64,
    pub(crate) attempts: Vec<Attempt>,
    pub(crate) blocked: Vec<Blocked>,
}

impl DependencyRun {
    fn validate(&mut self, row: &str, seed: u64) -> Result<(), Reason> {
        if !self.complete || !self.ready || self.count != self.attempts.len() + self.blocked.len() {
            return Err(Reason::ReportCut);
        }
        if self.seed != seed {
            return Err(Reason::UnclearLink);
        }
        for a in &mut self.attempts {
            if !service_label(&a.from) || !service_label(&a.to) {
                return Err(Reason::UnknownForm);
            }
            if row != "fault-visibility" {
                a.monitor = None;
            }
            if let Some(m) = &a.monitor
                && (!service_label(&m.metric) || m.alerts.iter().any(|(n, _)| !service_label(n)))
            {
                return Err(Reason::UnknownForm);
            }
        }
        let mut seen = BTreeSet::new();
        for b in &self.blocked {
            if ![&b.entry, &b.from, &b.to].iter().all(|n| service_label(n))
                || !seen.insert((&b.entry, &b.from, &b.to))
            {
                return Err(Reason::UnclearLink);
            }
        }
        Ok(())
    }
}

#[derive(Deserialize, Serialize)]
pub(crate) struct DependencyTrace {
    pub(crate) head: DependencyRun,
    pub(crate) bases: Vec<DependencyRun>,
}

pub(super) fn read(
    row: &str,
    text: &str,
    item: &str,
    tree: &str,
    bases: &[String],
) -> Result<Vec<EvidenceFact>, Reason> {
    let (mut head, mut earlier) =
        records::snapshots::<DependencyRun>(text, tree, bases, |s| &s.revision)?;
    head.validate(row, head.seed)?;
    for old in &mut earlier {
        old.validate(row, head.seed)?;
    }
    let data = DependencyTrace {
        head,
        bases: earlier,
    };
    Ok(vec![EvidenceFact {
        row: row.into(),
        item: item.into(),
        name: None,
        path: None,
        line: None,
        unit: None,
        value: 0.0,
        base: (bases.len() == 1).then_some(0.0),
        tries: None,
        text: Some(serde_json::to_string(&data).map_err(|_error| Reason::UnknownForm)?),
    }])
}
