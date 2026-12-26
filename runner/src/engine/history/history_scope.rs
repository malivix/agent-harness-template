//! The `HistoryScope` type.

/// How far back the commits go.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HistoryScope {
    /// From the merge base to the head. Always computed fresh. A gate gets only this one.
    ThisChange,
    /// 12 months, and at most 5,000 commits.
    Year,
}
