//! `harness/declared.toml`: what only the project knows, such as its layers and its services.

mod allowed;
mod critical_function;
mod data_rule;
mod decision_table;
mod declared_limit;
mod layers;
mod personal_data;
mod project_option;
mod service;
mod service_call;
mod state_table;
mod test_system;

pub use allowed::Allowed;
pub use critical_function::CriticalFunction;
pub use data_rule::DataRule;
pub use decision_table::DecisionTable;
pub use declared_limit::DeclaredLimit;
pub use layers::Layers;
pub use personal_data::PersonalData;
pub use project_option::ProjectOption;
pub use service::Service;
pub use service_call::ServiceCall;
pub use state_table::StateTable;
pub use test_system::TestSystem;

use std::path::Path;

use serde::Deserialize;

use crate::exit::HarnessError;

/// The declarations that count for a change. An empty one is what a project without the file has.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Declared {
    /// The allowed direction between parts.
    pub layers: Layers,
    /// Functions that must be tested harder.
    #[serde(rename = "critical")]
    pub criticals: Vec<CriticalFunction>,
    /// Services.
    #[serde(rename = "service")]
    pub services: Vec<Service>,
    /// Decision tables.
    #[serde(rename = "table")]
    pub tables: Vec<DecisionTable>,
    /// Allowed steps between states.
    pub states: Vec<StateTable>,
    /// Personal data.
    #[serde(rename = "data")]
    pub personal: Vec<PersonalData>,
    /// Settings and flags.
    #[serde(rename = "option")]
    pub options: Vec<ProjectOption>,
    /// Numbers that rows must keep.
    #[serde(rename = "limit")]
    pub limits: Vec<DeclaredLimit>,
    /// Queries that must find nothing.
    #[serde(rename = "rule")]
    pub rules: Vec<DataRule>,
    /// Addresses that an adapter may use. They count only from the merge base.
    #[serde(rename = "test_system")]
    pub test_systems: Vec<TestSystem>,
    /// Findings that the owner accepts. They count only from the merge base.
    #[serde(rename = "allow")]
    pub allowed: Vec<Allowed>,
}

impl Declared {
    /// Reads the file at `root` and at each merge base. Where a base has an entry, that one
    /// counts, so a change cannot loosen its own rules.
    ///
    /// # Errors
    ///
    /// For an unknown key or a file that cannot be read.
    pub fn load(_root: &Path, _bases: &[String]) -> Result<Self, HarnessError> {
        Err(HarnessError::not_built("harness/declared.toml"))
    }

    /// Reads the file as it stands at the commit `base`, to tell what the change adds. No file is
    /// no error and declares nothing.
    ///
    /// # Errors
    ///
    /// As [`Declared::load`].
    pub fn load_at(_root: &Path, _base: &str) -> Result<Self, HarnessError> {
        Err(HarnessError::not_built(
            "harness/declared.toml at a merge base",
        ))
    }
}

#[cfg(test)]
mod tests;
