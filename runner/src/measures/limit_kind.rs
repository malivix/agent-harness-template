//! The `LimitKind` type.

use serde::Deserialize;

/// The kinds of limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LimitKind {
    /// Beyond the edge now and not at any base. A finding needs no edge.
    New,
    /// Worse than at the base, and beyond the edge when there is one.
    Worse,
    /// Beyond the edge.
    Fixed,
    /// Among the worst of the project.
    Percentile,
    /// Compared with its own past. No mark until experiment X16 has set a rule.
    Trend,
    /// A value from `harness/declared.toml`.
    Declared,
    /// Each finding is shown, because no number would be honest.
    Each,
}
