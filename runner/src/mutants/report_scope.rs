//! The `ReportScope` type.

use serde::{Deserialize, Serialize};

/// Which lines the mutants of a report stand on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportScope {
    /// The changed lines.
    Change,
    /// A fixed sample of the whole project. Then every reaching test was asked about each mutant.
    Sample,
}
