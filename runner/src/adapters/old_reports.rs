//! The `OldReports` type.

/// The items of a request whose report was there before the run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OldReports {
    /// Those about the head.
    pub head: Vec<String>,
    /// Those with an old report of the merge base.
    pub base: Vec<String>,
}
