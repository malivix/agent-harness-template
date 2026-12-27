//! The `RowAnswers` type.

use super::{Finding, Gap, Measurement, Reason};

/// What a unit said about one row, before it is judged.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RowAnswers {
    /// How many items the unit looked at. `None` when it never said that it looked: then the row
    /// is unknown, whatever else it said.
    pub examined: Option<u64>,
    /// Findings of a presence or an absence row.
    pub findings: Vec<Finding>,
    /// Values of a value row, for the places that the change touches.
    pub values: Vec<Measurement>,
    /// How many values of other places the unit measured. With them a row without a value has an
    /// answer: nothing of it changed.
    pub others: u64,
    /// What the unit could not judge.
    pub gaps: Vec<Gap>,
    /// What the unit could not judge and what was in doubt before the change too. It hides nothing
    /// new, and without a base that is known it is a gap like the others.
    pub old_gaps: Vec<Gap>,
    /// The unit looked at each gap and each unclear link of the row. In `gaps` and in the doubtful
    /// findings are all that can hide something new, and `at_base` counts those at the base.
    pub is_weighed: bool,
    /// Why nothing that the unit says about the base counts, for example because it asked for the
    /// base and got an error.
    pub base_fault: Option<Reason>,
}

impl RowAnswers {
    /// The unit had nothing to say.
    pub(super) fn is_silent(&self) -> bool {
        self.examined.unwrap_or(0) == 0
            && self.findings.is_empty()
            && self.values.is_empty()
            && self.others == 0
            && self.gaps.is_empty()
            && self.old_gaps.is_empty()
    }
}
