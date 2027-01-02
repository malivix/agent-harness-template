//! `harness/declared.toml`: what only the project knows, such as its layers and its services.

mod allowed;
mod ban;
mod base;
mod build_input;
mod build_target;
mod call_alert;
mod column_rule;
mod combinations;
mod contrast;
mod critical_function;
mod data_rule;
mod database;
mod decision_table;
mod declared_limit;
mod environment;
mod erasure_store;
mod error_codes;
pub use erasure_store::ErasureStore;
mod fault;
mod layers;
mod message;
mod named_test;
mod partner;
mod personal_data;
mod privacy;
mod project_option;
mod recovery;
mod service;
mod service_call;
mod state_table;
mod store_total;
mod test_system;

pub use allowed::Allowed;
pub use ban::{Ban, BanKind};
pub use build_input::{BuildInput, Drift, Plan, Setup};
pub use build_target::BuildTarget;
pub use call_alert::CallAlert;
pub use column_rule::{ColumnPair, ColumnRule, Determines};
pub use combinations::Combinations;
pub use contrast::Contrast;
pub use critical_function::CriticalFunction;
pub use data_rule::DataRule;
pub use database::{Database, SmallTable};
pub use decision_table::DecisionTable;
pub use declared_limit::DeclaredLimit;
pub use environment::Environment;
pub use error_codes::ErrorCodes;
pub use layers::Layers;
pub use message::{Compatibility, Message};
pub use named_test::{NamedTest, TestCheck};
pub use partner::{Partner, PartnerKind, PartnerSide};
pub use personal_data::PersonalData;
pub use privacy::{PrivacyLedger, PrivacyRelease};
pub use project_option::ProjectOption;
pub(crate) use recovery::Promise;
pub use recovery::{Queue, Quorum};
pub use service::{Service, ServicePrice, ServiceRole};

/// Logical names shared by the declared service model and recorded calls.
pub(crate) fn service_label(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
}
pub use service_call::{DeadlineMode, Multiplicity, ServiceCall};
pub use state_table::StateTable;
pub use store_total::{StoreTotal, TotalSource};
pub use test_system::TestSystem;

use std::path::Path;

use serde::Deserialize;

use crate::exit::HarnessError;
use crate::git;

/// Its place.
const FILE: &str = "harness/declared.toml";
const BASE_FILE: &str = "harness/declared.toml (at the merge base)";

/// One evidenced item in the project's machine learning checklist.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct MlCheck {
    /// Section and number in the checklist.
    pub item: String,
    /// Automatic, manual, negative or not applicable.
    pub answer: String,
    /// Project-relative evidence file.
    pub file: String,
    /// First line is one.
    pub line: u32,
    /// Digest of the whole evidence file.
    pub sha256: String,
}

/// An external library and the job it does in one language.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Library {
    /// One supported import syntax.
    pub language: String,
    /// The package as imported, before any local alias.
    pub package: String,
    /// A short name such as http or json.
    pub job: String,
}

/// One exact dependency outside the target described by the named inventory.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InventoryExclusion {
    /// Inventory path relative to the project.
    pub file: String,
    /// Package URL with an exact version.
    pub package: String,
}

/// A previously issued report to read during an explicit release comparison.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MaintenanceReport {
    /// Supplied scores on each declared version and scale.
    Cvss,
    /// Published probability and separate percentile rank.
    Epss,
}
impl MaintenanceReport {
    pub(crate) const fn row(self) -> &'static str {
        match self {
            Self::Cvss => "cvss",
            Self::Epss => "epss",
        }
    }
}

/// The declarations that count for a change. An empty one is what a project without the file has.
#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Declared {
    /// Extra entries common to every merge base.
    #[serde(rename = "library")]
    pub libraries: Vec<Library>,
    /// The allowed direction between parts.
    pub layers: Layers,
    /// Functions that must be tested harder.
    #[serde(rename = "critical")]
    pub criticals: Vec<CriticalFunction>,
    /// Qualified types and calls the project asks the runner to flag.
    #[serde(rename = "ban")]
    pub bans: Vec<Ban>,
    /// Functions the project uses to write log messages.
    #[serde(rename = "log_wrapper")]
    pub log_wrappers: Vec<CriticalFunction>,
    /// Services.
    #[serde(rename = "service")]
    pub services: Vec<Service>,
    /// Alert rules for critical dependency calls.
    #[serde(rename = "call_alert")]
    pub call_alerts: Vec<CallAlert>,
    /// Decision tables.
    #[serde(rename = "table")]
    pub tables: Vec<DecisionTable>,
    /// Rates, backlogs and recovery targets.
    #[serde(rename = "queue")]
    pub queues: Vec<Queue>,
    /// Read and write requirements for fixed sets of replicas.
    #[serde(rename = "quorum")]
    pub quorums: Vec<Quorum>,
    /// Complete additive release histories by population.
    #[serde(rename = "privacy")]
    pub privacy_ledgers: Vec<PrivacyLedger>,
    /// Valid options and completed test configurations per suite.
    #[serde(rename = "combinations")]
    pub combinations: Vec<Combinations>,
    /// Allowed steps between states.
    pub states: Vec<StateTable>,
    /// Personal data.
    #[serde(rename = "data")]
    pub personal: Vec<PersonalData>,
    /// Disposable stores in a record deletion test.
    #[serde(rename = "erasure_store")]
    pub erasure_stores: Vec<ErasureStore>,
    /// Schemas that need to remain compatible with released messages.
    #[serde(rename = "message")]
    pub messages: Vec<Message>,
    /// Ordered SQL histories. The runner reads statements without executing them.
    #[serde(rename = "database")]
    pub databases: Vec<Database>,
    /// Selected fields and functional dependencies to discuss during review.
    #[serde(rename = "column_rule")]
    pub column_rules: Vec<ColumnRule>,
    /// The checklist completed for this revision.
    #[serde(rename = "ml_check")]
    pub ml_checks: Vec<MlCheck>,
    /// Small tables for which a scan is acceptable at every merge base.
    #[serde(rename = "small_table")]
    pub small_tables: Vec<SmallTable>,
    /// Identifier pattern and public list of released errors.
    pub error_codes: Option<ErrorCodes>,
    /// Only exclusions present at every merge base count.
    pub inventory_exclude: Vec<InventoryExclusion>,
    /// Foreground and background token pairs.
    pub contrast: Vec<Contrast>,
    /// Environments whose public examples should agree.
    #[serde(rename = "environment")]
    pub environments: Vec<Environment>,
    /// External readers and writers, accepted only at every merge base.
    #[serde(rename = "partner")]
    pub partners: Vec<Partner>,
    /// Settings and flags.
    #[serde(rename = "option")]
    pub options: Vec<ProjectOption>,
    /// Completed test results requested at every merge base.
    #[serde(rename = "named_test")]
    pub named_tests: Vec<NamedTest>,
    /// Project files read by a named build step.
    #[serde(rename = "build_input")]
    pub build_inputs: Vec<BuildInput>,
    /// Named jobs checked for changes on the second run.
    #[serde(rename = "setup")]
    pub setups: Vec<Setup>,
    /// Exact provider and type classifications for saved plans.
    #[serde(rename = "plan")]
    pub plans: Vec<Plan>,
    /// Scopes for observations of changes outside the project.
    #[serde(rename = "drift")]
    pub drift: Vec<Drift>,
    /// Compiler targets and the options allowed on each.
    #[serde(rename = "build_target")]
    pub build_targets: Vec<BuildTarget>,
    /// Outputs to compare across independent builds of the same revision.
    pub reproducible: Vec<String>,
    /// Stable labels for the artifacts that require signed release evidence.
    pub release_artifacts: Vec<String>,
    /// Read these existing local publications only when requested.
    pub maintenance_reports: Vec<MaintenanceReport>,
    /// Numbers that rows must keep.
    #[serde(rename = "limit")]
    pub limits: Vec<DeclaredLimit>,
    /// Queries that must find nothing.
    #[serde(rename = "rule")]
    pub rules: Vec<DataRule>,
    /// Paired totals in disposable stores after a fixture failure.
    #[serde(rename = "store_total")]
    pub store_totals: Vec<StoreTotal>,
    /// Addresses that an adapter may use. They count only from the merge base.
    #[serde(rename = "test_system")]
    pub test_systems: Vec<TestSystem>,
    /// SPDX identifiers allowed for external dependencies at every merge base.
    pub licence_allow: Vec<String>,
    /// Findings that the owner accepts. They count only from the merge base.
    #[serde(rename = "allow")]
    pub allowed: Vec<Allowed>,
}

impl Declared {
    /// Reads the file at `root` and at each merge base. Where a base has an entry, that one
    /// counts, so a change cannot loosen its own rules. Without a base nothing is accepted and no
    /// address is allowed.
    ///
    /// # Errors
    ///
    /// For an unknown key or a file that cannot be read.
    pub fn load(root: &Path, bases: &[String]) -> Result<Self, HarnessError> {
        Self::load_pair(root, bases).0
    }

    /// Keep the original bases for questions about earlier limits, even when
    /// the current file is invalid. Equal bytes can share a successful parse.
    pub(crate) fn load_pair(
        root: &Path,
        bases: &[String],
    ) -> (Result<Self, HarnessError>, Result<Vec<Self>, HarnessError>) {
        let path = root.join(FILE);
        let current = super::present(&path, std::fs::read_to_string(&path)).and_then(|text| {
            let head = Self::parse(text.as_deref(), &path)?;
            Ok((text, head))
        });
        let read = |base: &str| {
            let old = git::show(root, base, FILE)?;
            if let Ok((text, head)) = &current
                && &old == text
            {
                return Ok(head.clone());
            }
            Self::parse(old.as_deref(), Path::new(BASE_FILE))
        };
        let old = bases
            .iter()
            .map(|base| read(base))
            .collect::<Result<Vec<_>, _>>();
        let merged = current.and_then(|(_, head)| {
            old.as_deref()
                .map(|all| head.beside(all))
                .map_err(Clone::clone)
        });
        (merged, old)
    }

    /// Reads the file as it stands at the commit `base`, to tell what the change adds. No file is
    /// no error and declares nothing.
    ///
    /// # Errors
    ///
    /// As [`Declared::load`].
    pub fn load_at(root: &Path, base: &str) -> Result<Self, HarnessError> {
        let text = git::show(root, base, FILE)?;
        Self::parse(text.as_deref(), Path::new(BASE_FILE))
    }

    fn parse(text: Option<&str>, path: &Path) -> Result<Self, HarnessError> {
        #[cfg(test)]
        tests::PARSES.set(tests::PARSES.get() + 1);
        let declared: Self = super::parse_toml(text.unwrap_or_default(), path)?;
        match declared.fault()? {
            None => Ok(declared),
            Some(message) => Err(HarnessError::Config {
                path: path.to_path_buf(),
                line: None,
                message,
            }),
        }
    }
}

#[cfg(test)]
mod tests;
