//! The `RowReport` type.

use super::MeasureId;
use crate::engine::answer::{Gap, Place, RowAnswers};
use std::collections::{BTreeMap, BTreeSet};

/// What a unit said about one row, with what its limit needs.
#[derive(Clone, Debug, PartialEq)]
pub struct RowReport {
    /// The row.
    pub row: MeasureId,
    /// Non-source inputs parsed directly by the unit on each side.
    pub(super) inputs: Vec<(crate::engine::facts::SideSet, crate::engine::facts::FileId)>,
    /// The answers for `judge`.
    pub answers: RowAnswers,
    /// The values of the whole project, rising. Only a percentile needs them. For `judge`,
    /// `RowAnswers::others` says how many of them the change does not touch.
    pub population: Vec<f64>,
    /// Separate sorted populations for measures whose named values have different units.
    pub(super) by_name: BTreeMap<&'static str, Vec<f64>>,
    /// A fixed function sample already accounts for changed items.
    pub(super) sampled: bool,
    /// An upper bound for each rank when some counts are only lower bounds.
    /// Empty when the unit supplies no second population.
    pub upper_population: Vec<f64>,
    /// Helpers that tests reach but no product entry point reaches. These are not findings.
    pub test_only: Vec<Place>,
    /// Incompatible changes explicitly announced by the project.
    pub declared_breaks: Vec<Place>,
    /// Existing decisions whose fallback can handle a new member.
    pub covered_by_default: Vec<Place>,
    /// Number of new keys read at startup and total new keys, when known.
    pub startup: Option<(u64, u64)>,
    /// Imports by language and job at each side of the change.
    pub library_choices: Vec<super::LibraryChoice>,
    /// Counts for each completed test.
    pub test_runs: super::TestRuns,
    /// A note about how a value was counted. Most rows need none.
    pub notes: BTreeMap<Place, String>,
    /// A fixed lower limit that depends on the category of the measured item.
    pub(super) minimums: BTreeMap<Place, f64>,
    /// Comparisons with per-item declarations, including unbounded outcomes.
    pub(super) declared_results: BTreeMap<Place, super::Crossing>,
    /// Companion values with different units from the row's limit.
    pub(super) informational: BTreeSet<Place>,
    /// Independently unresolved items at otherwise readable locations.
    pub(super) item_gaps: Vec<Gap>,
    /// Members missing for the first time, when the totals alone cannot say.
    pub newly_missing: BTreeMap<Place, u64>,
}

impl RowReport {
    /// The report of a row that nobody asked about.
    pub(super) fn silent(row: MeasureId) -> Self {
        Self {
            row,
            inputs: Vec::new(),
            answers: RowAnswers::default(),
            population: Vec::new(),
            by_name: BTreeMap::new(),
            sampled: false,
            upper_population: Vec::new(),
            notes: BTreeMap::new(),
            item_gaps: Vec::new(),
            minimums: BTreeMap::new(),
            declared_results: BTreeMap::new(),
            informational: BTreeSet::new(),
            newly_missing: BTreeMap::new(),
            test_only: Vec::new(),
            declared_breaks: Vec::new(),
            covered_by_default: Vec::new(),
            startup: None,
            library_choices: vec![],
            test_runs: super::TestRuns::new(),
        }
    }
}
