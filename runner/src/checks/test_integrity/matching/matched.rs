//! The `Matched` type of the `matching` module, in its own file (CODE-13).

use crate::record::Finding;

use super::Move;

/// What the compare found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Matched {
    /// Every finding, in merge-base order.
    pub findings: Vec<Finding>,
    /// Every move the body hash confirmed.
    pub moves: Vec<Move>,
}
