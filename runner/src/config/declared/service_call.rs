//! The `ServiceCall` type.

use serde::Deserialize;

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
    /// It can go on without an answer.
    #[serde(default)]
    pub optional: bool,
}
