//! The `NotBuiltRow` type.

use super::MeasureId;

/// A row of the list that is not built, on purpose.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NotBuiltRow {
    /// Its name.
    pub id: MeasureId,
    /// Its name for people.
    pub name: String,
    /// The part of the list where it stands.
    pub area: String,
    /// Why.
    pub reason: String,
}
