//! The `RowReport` type.

use super::MeasureId;
use crate::engine::answer::RowAnswers;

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
}
