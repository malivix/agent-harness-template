//! The `Service` type.

use serde::Deserialize;

use super::ServiceCall;

/// Which paths to study in the declared resilience model.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ServiceRole {
    /// An ordinary dependency.
    #[default]
    Service,
    /// A starting point of a critical path.
    Critical,
    /// Excluded from critical paths.
    Development,
}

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
    /// Number of replicas of this dependency. One when absent.
    pub replicas: Option<u32>,
    /// Whether failures of different replicas are independent.
    pub independent_replicas: Option<bool>,
    /// How this service participates in critical paths.
    #[serde(default)]
    pub role: ServiceRole,
    /// The service keeps state across requests.
    #[serde(default)]
    pub stateful: bool,
    /// Distinct failure zones occupied by this service's replicas.
    pub zones: Option<u32>,
    /// The services that it calls.
    #[serde(default)]
    pub calls: Vec<ServiceCall>,
}
