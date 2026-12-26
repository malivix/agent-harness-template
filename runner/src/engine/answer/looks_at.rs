//! The `LooksAt` type.

use serde::Deserialize;

/// Where a finding of a presence or an absence row can be seen.
///
/// It decides what "nothing found" needs. A row that compares the base with the head sees nothing
/// when the file of the base was not read, and that is no pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LooksAt {
    /// The head alone shows every finding, and the base only says whether it is new. An import
    /// cycle is one. The unit reports all of them, new or not.
    Head,
    /// A finding shows only beside the base, such as a removed function. Without the whole base
    /// the row is never clear.
    Both,
}
