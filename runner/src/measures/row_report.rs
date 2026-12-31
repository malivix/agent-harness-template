//! The `RowReport` type.

use super::MeasureId;
use crate::engine::answer::{Place, RowAnswers};
use std::collections::BTreeMap;

/// What a unit said about one row, with what its limit needs.
#[derive(Clone, Debug, PartialEq)]
pub struct RowReport {
    /// The row.
    pub row: MeasureId,
    /// The answers for `judge`.
    pub answers: RowAnswers,
    /// The values of the whole project, rising. Only a percentile needs them. For `judge`,
    /// `RowAnswers::others` says how many of them the change does not touch.
    pub population: Vec<f64>,
    /// An upper bound for each rank when some counts are only lower bounds.
    /// Empty when the unit supplies no second population.
    pub upper_population: Vec<f64>,
    /// A note about how a value was counted. Most rows need none.
    pub notes: BTreeMap<Place, String>,
}

impl RowReport {
    /// The report of a row that nobody asked about.
    pub(super) fn silent(row: MeasureId) -> Self {
        Self {
            row,
            answers: RowAnswers::default(),
            population: Vec::new(),
            upper_population: Vec::new(),
            notes: BTreeMap::new(),
        }
    }
}
