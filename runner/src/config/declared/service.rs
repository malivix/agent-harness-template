//! The `Service` type.

use serde::Deserialize;

use super::ServiceCall;

/// A service and what it promises.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    /// Its name.
    pub name: String,
    /// Project-relative directory of this service's SQL files.
    pub sql_root: Option<String>,
    /// Time available to the caller, including retries and delays.
    pub deadline_ms: Option<u64>,
    /// Begin a separate model run with one invocation here.
    #[serde(default)]
    pub entry: bool,
    /// Maximum direct additional attempts to this service per entry invocation.
    pub retry_budget: Option<u64>,
    /// The promised share of answered calls, below 1.
    pub availability: Option<f64>,
    /// The services that it calls.
    #[serde(default)]
    pub calls: Vec<ServiceCall>,
}
