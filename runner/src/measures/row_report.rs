//! The `RowReport` type.

use super::MeasureId;
use crate::engine::answer::{Place, RowAnswers};
use std::collections::BTreeMap;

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
    /// A note about how a value was counted. Most rows need none.
    pub notes: BTreeMap<Place, String>,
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
            upper_population: Vec::new(),
            notes: BTreeMap::new(),
            newly_missing: BTreeMap::new(),
            test_only: Vec::new(),
            declared_breaks: Vec::new(),
            covered_by_default: Vec::new(),
            startup: None,
        }
    }
}
