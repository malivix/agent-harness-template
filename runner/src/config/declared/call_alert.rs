//! A named alert evaluated on a single local test series.
use serde::Deserialize;

/// One alert expected for a critical dependency.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CallAlert {
    /// Service making the call.
    pub caller: String,
    /// Dependency receiving it.
    pub to: String,
    /// Expected alert label.
    pub name: String,
    /// Public name of the recorded integer series.
    pub metric: String,
    /// Lowest observed value that qualifies.
    pub minimum: u32,
    /// Consecutive qualifying samples required.
    pub samples: u32,
    /// Time between observations on the test clock.
    pub step_ms: u32,
    /// Last time a firing counts after injection.
    pub window_ms: u32,
    /// Deadline for a valid result that fully hides a failure through retry.
    pub objective_ms: u32,
}
