//! The `CheckOutput` type of the `checks` module, in its own file (CODE-13).

use crate::engine::answer::Gap;
use crate::record::Finding;

/// What a check found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CheckOutput {
    /// How many items the check looked at. Each check states its unit.
    pub examined: u64,
    /// How many items it should have looked at, in the same unit. `None` when the check does not
    /// know; then only `examined` counts.
    pub expected: Option<u64>,
    /// What it could not look at, each with its reason.
    pub unread: Vec<Gap>,
    /// Every problem, in the order found.
    pub findings: Vec<Finding>,
    /// The reason the check had nothing to look at on this run, such as an event it does not
    /// cover. The runner renders it as `SKIP`. A check that always looks leaves it `None`.
    pub skipped: Option<String>,
    /// What the run could not tell. Built-in checks keep this in the row header.
    /// A passing program step prints it as a detail.
    pub note: Option<String>,
}

impl CheckOutput {
    /// The same output of a check that ends with an error for the first item that it cannot read.
    /// So one that came to its end has read all.
    #[must_use]
    pub(crate) fn whole(mut self) -> Self {
        self.expected = Some(self.examined);
        self
    }

    /// How many items it should have looked at and did not.
    #[must_use]
    pub fn missed(&self) -> u64 {
        let named = u64::try_from(self.unread.len()).unwrap_or(u64::MAX);
        let counted = self.expected.unwrap_or(0).saturating_sub(self.examined);
        named.max(counted)
    }
}
