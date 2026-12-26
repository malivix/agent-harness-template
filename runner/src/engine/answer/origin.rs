//! The `Origin` type.

/// Where the facts of an answer come from. The engine sets it from the fact groups that a row
/// declares, before its unit runs, because a false stored row that hides an item leaves no trace.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Origin {
    /// Computed in this run.
    #[default]
    Fresh,
    /// Some facts were read from the store.
    Stored {
        /// The Unix time of the oldest one.
        oldest: i64,
    },
}
