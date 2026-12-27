//! The `Limits` type.

use std::time::Instant;

/// The limits of one run of the engine.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Limits {
    /// Threads that read files. The result does not depend on it.
    pub threads: usize,
    /// Bytes that all readers may hold at once.
    pub memory: u64,
    /// When the report step ends. `None` for a gate.
    pub deadline: Option<Instant>,
    /// The most merge bases that are compared. With more the base is unknown.
    pub bases: usize,
    /// Functions in the sample that gives the percentiles.
    pub sample: usize,
    /// Tokens of a function that is kept for flow. A longer one is a gap.
    pub kept_tokens: u32,
    /// Steps for a unit or a join, for each token of the project.
    pub steps_per_token: u64,
}

impl Limits {
    /// The largest file, in bytes.
    pub const FILE_BYTES: usize = 8 << 20;
    /// The most tokens in a file, without the last one.
    pub const FILE_TOKENS: usize = 2_000_000;
    /// The deepest nesting.
    pub const DEPTH: u32 = 256;

    /// The limits of the report step.
    #[must_use]
    pub fn report(deadline: Instant) -> Self {
        Self {
            deadline: Some(deadline),
            ..Self::gate()
        }
    }

    /// The limits of a step that can stop a change: no deadline.
    #[must_use]
    pub fn gate() -> Self {
        let cores = std::thread::available_parallelism().map_or(1, usize::from);
        Self {
            threads: cores.min(8),
            memory: 256 << 20,
            deadline: None,
            bases: 4,
            sample: 2_000,
            kept_tokens: 20_000,
            steps_per_token: 40,
        }
    }
}
