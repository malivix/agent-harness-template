//! The `Components` type.

/// The cycles of a graph. Two nodes with one number reach each other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Components {
    /// The number of each node. A node has a number not below those that it leads to, so the
    /// numbers are a reversed order without cycles.
    pub of: Vec<u32>,
    /// How many numbers there are.
    pub count: u32,
}
