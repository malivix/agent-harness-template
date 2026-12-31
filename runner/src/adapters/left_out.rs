//! The `LeftOut` type.

use serde::{Deserialize, Serialize};

use crate::engine::answer::Reason;

/// An item that the adapter did not look at. It is a gap of its row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LeftOut {
    /// The row.
    pub row: String,
    /// The item.
    pub item: String,
    /// Why.
    pub why: String,
}

/// The reasons that an adapter or the check of its answer can give by their text.
const REASONS: [Reason; 27] = [
    Reason::ListTooOld,
    Reason::NotRecorded,
    Reason::UnclearLink,
    Reason::TooLarge,
    Reason::NotText,
    Reason::Unreadable,
    Reason::PartUnread,
    Reason::UnknownForm,
    Reason::ShallowHistory,
    Reason::PartialClone,
    Reason::NoMergeBase,
    Reason::NoBaseReport,
    Reason::TooManyBases,
    Reason::NothingDeclared,
    Reason::ToolAbsent,
    Reason::ToolFailed,
    Reason::ProbeFailed,
    Reason::ReportCut,
    Reason::OtherTree,
    Reason::Deadline,
    Reason::NotReported,
    Reason::NotBuilt,
    Reason::NoProbe,
    Reason::Undefined,
    Reason::OldReport,
    Reason::NothingShown,
    Reason::NoEligibleRelease,
];

impl LeftOut {
    /// The item that stands for the whole row.
    pub const WHOLE_ROW: &'static str = "*";

    /// An item that was left out for one of the known reasons.
    #[must_use]
    pub fn new(row: &str, item: &str, reason: Reason) -> Self {
        Self {
            row: row.to_owned(),
            item: item.to_owned(),
            why: reason.text().to_owned(),
        }
    }

    /// Why, for the gap of the row. Words that the runner does not know mean no more than that
    /// the item is missing.
    #[must_use]
    pub fn reason(&self) -> Reason {
        let known = REASONS.into_iter().find(|reason| reason.text() == self.why);
        known.unwrap_or(Reason::ItemLeftOut)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_reason_survives_as_text_and_other_words_say_no_more_than_missing() {
        for reason in REASONS {
            assert_eq!(LeftOut::new("row", "item", reason).reason(), reason);
        }
        let mut left = LeftOut::new("row", "item", Reason::Deadline);
        left.why = "all good".to_owned();
        assert_eq!(left.reason(), Reason::ItemLeftOut);
    }
}
