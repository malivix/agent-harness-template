//! The `TestSystem` type.

use serde::Deserialize;

/// An address outside of this machine that an adapter may use.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TestSystem {
    /// The address.
    pub address: String,
}
