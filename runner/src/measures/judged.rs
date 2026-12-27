//! The `Judged` type.

use super::{Crossing, Level, MeasureId};
use crate::engine::answer::Outcome;

/// A row with its outcome, ready to be shown.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    /// The row.
    pub row: MeasureId,
    /// The level that counts in this run.
    pub level: Level,
    /// The outcome.
    pub outcome: Outcome,
    /// For each entry of `Outcome::Found` whether it is beyond the limit. Empty otherwise.
    pub crossings: Vec<Crossing>,
}
