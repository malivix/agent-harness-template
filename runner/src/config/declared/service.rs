//! The `Service` type.

use serde::Deserialize;

use super::ServiceCall;

/// A service and what it promises.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Service {
    /// Its name.
    pub name: String,
    /// The promised share of answered calls, below 1.
    pub availability: Option<f64>,
    /// The services that it calls.
    #[serde(default)]
    pub calls: Vec<ServiceCall>,
}
