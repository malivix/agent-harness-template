//! The `ServiceCall` type.

use serde::Deserialize;

/// What ends the caller's wait during retries.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(from = "bool")]
pub enum DeadlineMode {
    /// Each attempt gets its own timeout.
    #[default]
    PerAttempt,
    /// The caller can stop all attempts together.
    Shared,
}

impl From<bool> for DeadlineMode {
    fn from(shared: bool) -> Self {
        if shared {
            Self::Shared
        } else {
            Self::PerAttempt
        }
    }
}

/// A call from one service to another.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ServiceCall {
    /// The other service.
    pub to: String,
    /// A message sent without waiting for the recipient to return.
    #[serde(default)]
    pub asynchronous: bool,
    /// How long it waits.
    pub timeout_ms: Option<u64>,
    /// How often it tries, with the first time.
    pub tries: Option<u32>,
    /// Total delay between attempts, in milliseconds.
    pub wait_ms: Option<u64>,
    /// The caller's deadline caps all attempts and delays together.
    #[serde(default)]
    pub shared_deadline: DeadlineMode,
    /// It can go on without an answer.
    #[serde(default)]
    pub optional: bool,
}
