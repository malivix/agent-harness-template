//! The `RunResult` type of the `verify` module, in its own file (CODE-13).

use super::StepTime;
use crate::record::StepRecord;
use crate::verify::render::Row;
use std::time::Duration;

/// What a run produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RunResult {
    /// The rows, in plan order. A `GATE-DIFF` row follows its step's row.
    pub rows: Vec<Row>,
    /// The wall time of each step that ran.
    pub walls: Vec<StepTime>,
    /// The records of the steps that ran, in plan order.
    pub records: Vec<StepRecord>,
    /// The wall time of the tier.
    pub wall: Duration,
}
