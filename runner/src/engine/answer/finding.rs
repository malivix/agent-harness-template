//! The `Finding` type.

use super::{BaseMatch, LinkCount, Place, Sides, Value};

/// One thing that a presence or an absence row found at the head.
#[derive(Clone, Debug, PartialEq)]
pub struct Finding {
    /// Where.
    pub place: Place,
    /// Its size, when it has one. [`Finding::new`] sets 1.
    pub sides: Sides,
    /// Presence: the links that the finding rests on. Absence: the users that were found, so a
    /// true finding has none.
    pub links: LinkCount,
    /// One entry for each merge base, in the order of `Change::bases`. Left empty when the row
    /// does not look at the base. A missing entry counts as not known.
    pub at_base: Vec<BaseMatch>,
    /// One plain line for people.
    pub text: String,
    /// Optional diagnosis at the same site, separate from the text used to match saved reviews.
    pub also_reported_by: Option<&'static str>,
    /// Optional answer to an existing review question. Kept apart from its identity.
    pub question: Option<Box<ReviewQuestion>>,
}

/// A prompt in the selected review, independent of any approval or grade.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ReviewQuestion {
    /// The comparison, topic and location the answer belongs to.
    pub key: String,
    /// Open, or an answer with its supporting location.
    pub status: String,
    /// Additional sites outside the shared limit, shown on one question only.
    pub remaining: usize,
}

impl Finding {
    /// A finding that rests on no link and was not compared with a base.
    #[must_use]
    pub fn new(place: Place, text: impl Into<String>) -> Self {
        Self {
            place,
            sides: Sides::head(Value::count(1)),
            links: LinkCount::default(),
            at_base: Vec::new(),
            text: text.into(),
            also_reported_by: None,
            question: None,
        }
    }
}
