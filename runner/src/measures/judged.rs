//! The `Judged` type.

use super::{Crossing, Level, MeasureId};
use crate::engine::answer::{Outcome, Place};

/// Counts by declared test and unit, including successful traversals.
pub type TestRuns =
    std::collections::BTreeMap<String, std::collections::BTreeMap<&'static str, usize>>;

/// Imports of recognized libraries and their effective number on one side.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize)]
pub struct LibraryCounts {
    /// External import sites, by library.
    pub imports: std::collections::BTreeMap<String, u64>,
    /// Two to the power of the entropy in bits. Absent without any import.
    pub effective: Option<f64>,
}

/// One language and job, including jobs without a new alternative.
#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct LibraryChoice {
    /// The language of the importing file.
    pub language: String,
    /// The purpose of these libraries.
    pub job: String,
    /// The current imports.
    pub head: LibraryCounts,
    /// Earlier imports in merge base order.
    pub bases: Vec<LibraryCounts>,
}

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
    /// Counts are visible independently of warnings about new libraries.
    pub library_choices: Vec<LibraryChoice>,
    /// Counts for each completed test, including clear results.
    pub test_runs: TestRuns,
    /// For each entry of `Outcome::Found` whether it is beyond the limit. Empty otherwise.
    pub crossings: Vec<Crossing>,
}
