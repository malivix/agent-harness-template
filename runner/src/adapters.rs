//! Adapters: programs that find out what no source file says, such as coverage or whether a
//! query fits its database. One contract holds for all of them: section C.5 of the design.
//!
//! The runner writes a [`Request`], the adapter answers with [`Evidence`], and only the runner
//! judges. An adapter that lies, forgets an item or ends too early makes its rows unknown.

mod adapter;
mod changed_lines;
mod evidence;
mod evidence_fact;
mod left_out;
mod not_built_adapter;
mod old_reports;
mod placed_probe;
mod probe;
mod project_root;
mod records;
mod request;
mod request_probe;
mod room;

mod bench;
mod browser;
pub(crate) use browser::PageResult;
mod builds;
pub(crate) use builds::Observation;
mod counted_copy;
pub(crate) use counted_copy::fallback_form;
mod coverage;
mod data_rows;
mod database_rig;
pub(crate) use database_rig::{ConcurrentRuns, DriverCounts, LockCounts, PageGrowth, Preparation};
mod formal;
mod fuzz;
mod mutation;
pub(crate) mod named_tests;
pub(crate) use named_tests::{Observed, TestRecord};
mod operations;
mod outside_lists;
pub(crate) use outside_lists::{
    Admission, CheckHistory, ProofStatus, Publication, PublishedReading, ReleaseProof, Spelling,
    criticality_stamp, fetch_lists, release_day,
};
pub(crate) mod overlay;
mod proof_files;
mod runtime_checkers;
mod service_rig;
pub(crate) use service_rig::{
    Attempt, Blocked, DependencyRun, DependencyTrace, Fault, Monitor, PairedTotals,
    ReplyObservation, TraceObservation,
};
pub(crate) use service_rig::{Statistic as ServiceStatistic, Surge};
mod test_reports;
mod tool_reports;

pub use adapter::Adapter;
pub use changed_lines::ChangedLines;
pub use evidence::Evidence;
pub use evidence_fact::EvidenceFact;
pub use left_out::LeftOut;
pub(crate) use mutation::of_run as of_mutants;
pub use not_built_adapter::NotBuiltAdapter;
pub use old_reports::OldReports;
pub use placed_probe::PlacedProbe;
pub use probe::{failed_rows, place_probes};
pub use request::Request;
pub use request_probe::RequestProbe;
pub use room::Room;
pub(crate) use tool_reports::{base_of, can_read};

use project_root::project_root;

/// Every built-in adapter. `harness adapter <name>` runs one.
pub const ADAPTERS: &[&dyn Adapter] = &[
    &bench::ADAPTER,
    &browser::ADAPTER,
    &builds::ADAPTER,
    &counted_copy::ADAPTER,
    &coverage::ADAPTER,
    &data_rows::ADAPTER,
    &database_rig::ADAPTER,
    &formal::ADAPTER,
    &fuzz::ADAPTER,
    &tool_reports::licences::ADAPTER,
    &mutation::ADAPTER,
    &named_tests::ADAPTER,
    &operations::ADAPTER,
    &outside_lists::ADAPTER,
    &overlay::ADAPTER,
    &proof_files::ADAPTER,
    &runtime_checkers::ADAPTER,
    &service_rig::ADAPTER,
    &test_reports::ADAPTER,
    &tool_reports::ADAPTER,
];

#[cfg(test)]
mod tests;
