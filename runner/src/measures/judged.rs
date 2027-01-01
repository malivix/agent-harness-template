//! The `Judged` type.

use super::{Crossing, Level, MeasureId};
use crate::engine::answer::{Outcome, Place};

/// Counts by declared test and unit, including successful traversals.
pub type TestRuns =
    std::collections::BTreeMap<String, std::collections::BTreeMap<&'static str, usize>>;

/// A row with its outcome, ready to be shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    /// The row.
    pub row: MeasureId,
    /// The level that counts in this run.
    pub level: Level,
    /// The outcome.
    pub outcome: Outcome,
    /// Helpers that tests reach but no product entry point reaches. These are not findings.
    pub test_only: Vec<Place>,
    /// Incompatible changes explicitly announced by the project.
    pub declared_breaks: Vec<Place>,
    /// Existing decisions whose fallback can handle a new member.
    pub covered_by_default: Vec<Place>,
    /// Number of new keys read at startup and total new keys, when known.
    pub startup: Option<(u64, u64)>,
    /// Counts for each completed test, including clear results.
    pub test_runs: TestRuns,
    /// For each entry of `Outcome::Found` whether it is beyond the limit. Empty otherwise.
    pub crossings: Vec<Crossing>,
}
