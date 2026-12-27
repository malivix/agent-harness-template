//! The `Outcome` type.

use super::{Bound, Finding, Gap, Newness, Origin, Reason};

/// The judged answer of one row.
#[derive(Clone, Debug, PartialEq)]
pub enum Outcome {
    /// Something is here. For a value row each entry is one value.
    Found {
        /// The findings, each with its newness.
        rows: Vec<(Finding, Newness)>,
        /// Whether these are all, or at least these. For values the weakest of their bounds.
        bound: Bound,
        /// What could not be judged.
        open: Vec<Gap>,
        /// Where the facts come from.
        origin: Origin,
    },
    /// Everything was read, and there is nothing.
    Clear {
        /// How many items were looked at. Never 0.
        examined: u64,
        /// Where the facts come from.
        origin: Origin,
    },
    /// Everything was read and measured, and the change touches none of the values.
    Unchanged {
        /// How many values there are in the project. Never 0.
        others: u64,
        /// Where the facts come from.
        origin: Origin,
    },
    /// The change brought nothing, and something was unread or unclear before it too. What is
    /// hidden there is no news, and nobody says that there is nothing.
    NoneNew {
        /// How many items were looked at.
        examined: u64,
        /// What nobody could judge, before the change and after it.
        open: Vec<Gap>,
        /// Where the facts come from.
        origin: Origin,
    },
    /// No answer.
    Unknown {
        /// Each reason once, sorted. Never empty.
        why: Vec<Reason>,
        /// What could not be judged.
        open: Vec<Gap>,
        /// Where the facts come from.
        origin: Origin,
    },
    /// The project has nothing of this kind, for example no SQL.
    NotHere,
}
