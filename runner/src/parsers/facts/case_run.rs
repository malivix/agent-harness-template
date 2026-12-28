//! The `CaseRun` type.

use serde::Deserialize;

use crate::ledger::{Class, Entry};

/// Runs of a made project that are all the same, as the ledger keeps them.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseRun {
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
        let mut entry = Entry::new("run", "fast", Class::Run, 0);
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
