//! The `CaseRun` type.

use serde::Deserialize;

use crate::ledger::{Class, Entry};

/// Runs of a made project that are all the same, as the ledger keeps them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseRun {
    /// Which tier ran. Older examples use the fast check.
    pub tier: Option<String>,
    /// The failing tests known to a full run.
    pub failures: Option<crate::ledger::TestFailures>,
    /// Failed steps that finished their checks.
    #[serde(default)]
    pub completed_stops: Vec<String>,
    /// How many.
    #[serde(default = "one")]
    pub times: usize,
    /// The time of the whole run. A run of some steps has none.
    pub wall_ms: Option<u64>,
    /// The steps and how each ended.
    #[serde(default)]
    pub steps: Vec<(String, String)>,
    /// The time of each step that ran.
    #[serde(default)]
    pub step_ms: Vec<(String, u64)>,
    /// Saved scheduled values to compare with the current measurement.
    #[serde(default)]
    pub values: Vec<(String, String, serde_json::Value)>,
    /// The Git tree of the files.
    pub tree: Option<String>,
    /// The session that started it.
    pub session: Option<String>,
    /// Whether the build folder was new.
    pub cold: Option<bool>,
    /// The compiler.
    pub tool: Option<String>,
}

fn one() -> usize {
    1
}

impl CaseRun {
    pub(super) fn entries(&self) -> impl Iterator<Item = Entry> {
        let mut entry = if self.values.is_empty() {
            Entry::new("run", self.tier.as_deref().unwrap_or("fast"), Class::Run, 0)
        } else {
            Entry::new("value", "scheduled", Class::Run, 0)
        };
        entry.values.clone_from(&self.values);
        entry.failures.clone_from(&self.failures);
        entry.completed_stops.clone_from(&self.completed_stops);
        entry.wall_ms = self.wall_ms;
        entry.steps.clone_from(&self.steps);
        entry.step_ms.clone_from(&self.step_ms);
        entry.tree.clone_from(&self.tree);
        entry.session.clone_from(&self.session);
        entry.cold = self.cold;
        entry.tool.clone_from(&self.tool);
        std::iter::repeat_n(entry, self.times)
    }
}
