//! The `MutantKind` type.

use serde::{Deserialize, Serialize};

/// What a mutant changes. The order is that of the list: the first says most.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MutantKind {
    /// The function returns a simple value at once.
    Emptied,
    /// A call that stands alone is left out.
    LeftOutCall,
    /// `if x` becomes `if !x`.
    TurnedCondition,
    /// `and` for `or`, or the other way round.
    AndOr,
    /// The edge of a comparison: `<` for `<=`, or `==` for `!=`.
    Edge,
}
