//! The `PlacedProbe` type.

use super::RequestProbe;

/// A probe as the runner knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlacedProbe {
    /// What the adapter is told.
    pub probe: RequestProbe,
    /// It holds the fault, not the look-alike.
    pub is_fault: bool,
}
