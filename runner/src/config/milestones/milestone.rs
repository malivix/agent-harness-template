//! The `Milestone` type of the `milestones` module, in its own file (CODE-13).

/// One milestone of `harness/milestones.toml`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Milestone {
    /// The milestone ID, such as `M1`.
    pub id: String,
    /// The feature IDs whose acceptance tests the milestone runs, such as `T-01`.
    pub accept: Vec<String>,
}
