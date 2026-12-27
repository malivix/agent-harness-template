//! The `FixtureState` type.

/// The end of a fixture.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FixtureState {
    /// As expected.
    Passed,
    /// Not as expected, with what differs.
    Failed(String),
    /// There is no fixture, or one without a look-alike. It never counts as passed.
    Missing,
    /// The row has no limit that could be crossed.
    NotNeeded,
}
