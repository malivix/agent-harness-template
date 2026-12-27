//! The `StoreMode` type.

/// Whether a run uses the store.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StoreMode {
    /// It reads and writes.
    On {
        /// The size above which old tables are dropped.
        max_bytes: u64,
    },
    /// In CI, with `--rerun`, and for a gate.
    Off,
}
