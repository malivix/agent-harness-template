//! The `Claim` type.

use serde::Deserialize;

/// What a row says when it speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Claim {
    /// "Here is one." True even if other files were not read.
    Presence,
    /// "It is missing": no user, no test, no limit. Each finding needs the whole scope.
    Absence,
    /// A number.
    Value,
}
