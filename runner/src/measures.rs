//! The measures: a catalog of rows, and the units that answer them.
//!
//! To build a unit, replace the constant `UNIT` in its file by your own type. Its catalog file,
//! its place in [`UNITS`] and its name are there. Nothing outside of the unit changes.

mod answers;
pub(crate) mod architecture;
mod catalog;
mod changed;
mod comment;
mod counted;
mod crossing;
mod judged;
mod level;
mod limit;
mod limit_kind;
mod measure_id;
mod not_built_row;
mod not_built_unit;
mod package_records;
mod proof;
mod row;
mod row_report;
mod row_text;
pub mod run;
mod run_when;
mod runs;
mod scope;
mod trends;
pub(crate) use trends::history_item;
mod unit;
mod unit_entry;
mod unit_name;
mod unread;
mod view;
mod view_parts;
mod word_list;

mod bench;
mod browser;
mod builds;
pub(crate) use builds::{budgets, input_items, target_items};
mod calls;
mod cases;
mod contracts;
mod copies;
mod counted_copy;
mod coverage;
mod data_flow;
mod data_rows;
mod database_rig;
mod declared_tables;
mod dependencies;
pub(crate) use dependencies::{registry_name, valid_exclusion};
mod existing;
mod fixtures;
mod flow_site;
mod formal;
mod fuzz;
mod graph;
pub(crate) use graph::valid_libraries;
mod handlers;
pub(crate) mod history;
mod intervals;
mod licences;
pub(crate) use licences::licence_gap;
mod marks;
mod meaning;
mod mutation;
mod named_tests;
pub(crate) use named_tests::named_items;
mod names;
mod operations;
mod outside_lists;
pub(crate) use outside_lists::{admission_items, new_items, release_items};
mod overlay;
mod past_runs;
mod paths;
mod people_records;
mod proof_files;
mod questions;
mod run_records;
mod runtime_checkers;
mod schema;
mod security;
mod service_rig;
mod services;
mod settings;
mod setup_files;
mod shape;
mod size;
mod step_way;
mod test_reports;
mod tests;

/// Supply the same test notes in an isolated example as in a full reading.
pub(crate) fn test_reader() -> &'static dyn Unit {
    &tests::UNIT
}
mod tool_reports;
mod types;
#[cfg(test)]
mod weighed_tests;
mod words;

pub use answers::Answers;
pub use catalog::Catalog;
pub(crate) use changed::is_changed;
pub use counted::Counted;
pub use crossing::Crossing;
pub use judged::{Judged, LibraryChoice, LibraryCounts, TestRuns};
pub use level::Level;
pub use limit::Limit;
pub use limit_kind::LimitKind;
pub use measure_id::MeasureId;
pub use not_built_row::NotBuiltRow;
pub use not_built_unit::NotBuiltUnit;
pub use past_runs::PastRuns;
pub use proof::Proof;
pub use row::Row;
pub use row_report::RowReport;
pub use row_text::RowText;
pub use run_when::RunWhen;
pub use runs::Runs;
pub use scope::Scope;
pub use step_way::StepWay;
pub use unit::Unit;
pub use unit_entry::UnitEntry;
pub use unit_name::UnitName;
pub use view::View;
pub use view_parts::ViewParts;

/// Every unit with its part of the catalog.
pub const UNITS: &[UnitEntry] = &[
    UnitEntry {
        unit: &bench::UNIT,
        catalog: include_str!("measures/bench.toml"),
    },
    UnitEntry {
        unit: &browser::UNIT,
        catalog: include_str!("measures/browser.toml"),
    },
    UnitEntry {
        unit: &builds::UNIT,
        catalog: include_str!("measures/builds.toml"),
    },
    UnitEntry {
        unit: &calls::UNIT,
        catalog: include_str!("measures/calls.toml"),
    },
    UnitEntry {
        unit: &cases::UNIT,
        catalog: include_str!("measures/cases.toml"),
    },
    UnitEntry {
        unit: &contracts::UNIT,
        catalog: include_str!("measures/contracts.toml"),
    },
    UnitEntry {
        unit: &copies::UNIT,
        catalog: include_str!("measures/copies.toml"),
    },
    UnitEntry {
        unit: &counted_copy::UNIT,
        catalog: include_str!("measures/counted_copy.toml"),
    },
    UnitEntry {
        unit: &coverage::UNIT,
        catalog: include_str!("measures/coverage.toml"),
    },
    UnitEntry {
        unit: &data_flow::UNIT,
        catalog: include_str!("measures/data_flow.toml"),
    },
    UnitEntry {
        unit: &data_rows::UNIT,
        catalog: include_str!("measures/data_rows.toml"),
    },
    UnitEntry {
        unit: &database_rig::UNIT,
        catalog: include_str!("measures/database_rig.toml"),
    },
    UnitEntry {
        unit: &declared_tables::UNIT,
        catalog: include_str!("measures/declared_tables.toml"),
    },
    UnitEntry {
        unit: &dependencies::UNIT,
        catalog: include_str!("measures/dependencies.toml"),
    },
    UnitEntry {
        unit: &existing::UNIT,
        catalog: include_str!("measures/existing.toml"),
    },
    UnitEntry {
        unit: &fixtures::UNIT,
        catalog: include_str!("measures/fixtures.toml"),
    },
    UnitEntry {
        unit: &formal::UNIT,
        catalog: include_str!("measures/formal.toml"),
    },
    UnitEntry {
        unit: &fuzz::UNIT,
        catalog: include_str!("measures/fuzz.toml"),
    },
    UnitEntry {
        unit: &graph::UNIT,
        catalog: include_str!("measures/graph.toml"),
    },
    UnitEntry {
        unit: &handlers::UNIT,
        catalog: include_str!("measures/handlers.toml"),
    },
    UnitEntry {
        unit: &history::UNIT,
        catalog: include_str!("measures/history.toml"),
    },
    UnitEntry {
        unit: &intervals::UNIT,
        catalog: include_str!("measures/intervals.toml"),
    },
    UnitEntry {
        unit: &licences::UNIT,
        catalog: include_str!("measures/licences.toml"),
    },
    UnitEntry {
        unit: &marks::UNIT,
        catalog: include_str!("measures/marks.toml"),
    },
    UnitEntry {
        unit: &mutation::UNIT,
        catalog: include_str!("measures/mutation.toml"),
    },
    UnitEntry {
        unit: &named_tests::UNIT,
        catalog: include_str!("measures/named_tests.toml"),
    },
    UnitEntry {
        unit: &names::UNIT,
        catalog: include_str!("measures/names.toml"),
    },
    UnitEntry {
        unit: &operations::UNIT,
        catalog: include_str!("measures/operations.toml"),
    },
    UnitEntry {
        unit: &outside_lists::UNIT,
        catalog: include_str!("measures/outside_lists.toml"),
    },
    UnitEntry {
        unit: &overlay::UNIT,
        catalog: include_str!("measures/overlay.toml"),
    },
    UnitEntry {
        unit: &paths::UNIT,
        catalog: include_str!("measures/paths.toml"),
    },
    UnitEntry {
        unit: &people_records::UNIT,
        catalog: include_str!("measures/people_records.toml"),
    },
    UnitEntry {
        unit: &proof_files::UNIT,
        catalog: include_str!("measures/proof_files.toml"),
    },
    UnitEntry {
        unit: &questions::UNIT,
        catalog: include_str!("measures/questions.toml"),
    },
    UnitEntry {
        unit: &run_records::UNIT,
        catalog: include_str!("measures/run_records.toml"),
    },
    UnitEntry {
        unit: &runtime_checkers::UNIT,
        catalog: include_str!("measures/runtime_checkers.toml"),
    },
    UnitEntry {
        unit: &schema::UNIT,
        catalog: include_str!("measures/schema.toml"),
    },
    UnitEntry {
        unit: &security::UNIT,
        catalog: include_str!("measures/security.toml"),
    },
    UnitEntry {
        unit: &service_rig::UNIT,
        catalog: include_str!("measures/service_rig.toml"),
    },
    UnitEntry {
        unit: &services::UNIT,
        catalog: include_str!("measures/services.toml"),
    },
    UnitEntry {
        unit: &settings::UNIT,
        catalog: include_str!("measures/settings.toml"),
    },
    UnitEntry {
        unit: &setup_files::UNIT,
        catalog: include_str!("measures/setup_files.toml"),
    },
    UnitEntry {
        unit: &shape::UNIT,
        catalog: include_str!("measures/shape.toml"),
    },
    UnitEntry {
        unit: &size::UNIT,
        catalog: include_str!("measures/size.toml"),
    },
    UnitEntry {
        unit: &test_reports::UNIT,
        catalog: include_str!("measures/test_reports.toml"),
    },
    UnitEntry {
        unit: &tests::UNIT,
        catalog: include_str!("measures/tests.toml"),
    },
    UnitEntry {
        unit: &tool_reports::UNIT,
        catalog: include_str!("measures/tool_reports.toml"),
    },
    UnitEntry {
        unit: &types::UNIT,
        catalog: include_str!("measures/types.toml"),
    },
    UnitEntry {
        unit: &words::UNIT,
        catalog: include_str!("measures/words.toml"),
    },
];
