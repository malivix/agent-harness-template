//! The measure engine: reads all source files once and joins them, for all measures together.
//!
//! The way of a file: [`sources`] lists it, a worker of [`read()`] turns its bytes into tokens
//! and those into a tree, and [`record()`] keeps what stays. A [`Project`] holds the records of
//! one side and joins them when a unit asks. A unit of [`measures`](crate::measures) says what it
//! found, and [`answer::judge`] turns that and what was read into an outcome.
//!
//! What holds everywhere:
//!
//! - **Time is linear by construction.** Readers draw from [`Fuel`], and joins and units from
//!   [`Work`]. Whoever loops over more than its input draws first.
//! - **An error is a [`Reason`](answer::Reason) and ends in "unknown".** Nothing here panics,
//!   prints or guesses. A part that is not built says so.
//! - **The result does not depend on the number of threads.** Workers have their own tables,
//!   and one step joins them in the order of the files.

pub mod answer;
mod bit_set;
mod budget;
mod byte_source;
mod components;
mod copies;
mod def_use;
mod dependency;
pub mod facts;
mod flow;
mod fuel;
mod graph;
mod grouped;
mod history;
mod import_alias;
mod in_order;
mod joined;
mod kept;
mod lexer;
mod limits;
mod links;
mod names;
mod notes;
mod package_entry;
mod project;
mod project_parts;
mod project_settings;
mod read;
mod read_plan;
mod reading;
mod record;
mod row_index;
mod slots;
mod source;
mod source_package;
mod ticket;
mod tree;
mod unread;
mod work;
mod work_counts;

pub use bit_set::BitSet;
pub use budget::Budget;
pub use byte_source::ByteSource;
pub use components::Components;
pub use copies::{CopyBlock, CopyIndex, CopySpan, FoundCopies, copy_index};
pub use def_use::{DefUse, Definition, NameRead, def_use};
pub use dependency::{Dependency, DependencyKind};
pub use flow::{EdgeKind, FlowBlock, FlowEdge, FlowGraph, flow};
pub use fuel::Fuel;
pub use graph::Graph;
pub use grouped::Grouped;
pub(crate) use history::branch_lines;
pub use history::{
    CommitFacts, CommitKind, CommitLines, FileChange, FileLines, History, HistoryScope, Patch,
    VisitPatch, commit_lines, headers_before, history, read_patches,
};
pub use import_alias::ImportAlias;
pub(crate) use in_order::in_order;
pub use lexer::{LineBreaks, Scanner, tokens};
pub use limits::Limits;
pub use links::{
    CallLinks, ImportEdge, ImportGraph, LoadedImport, NameUses, OutsideImport, UnresolvedImport,
    call_links, imports, name_uses,
};
pub(crate) use links::{Family, STANDARD, Written};
pub use names::NameTable;
pub use notes::Notes;
pub use package_entry::{EntryKind, PackageEntry};
pub use project::Project;
pub(crate) use project::workers::in_runs;
pub use project_parts::ProjectParts;
pub use project_settings::ProjectSettings;
pub use read::read;
pub use read_plan::ReadPlan;
pub use reading::Reading;
pub use record::record;
pub use row_index::RowIndex;
pub use source::{Checkout, changed_since, sources};
pub(crate) use source::{PULL_REQUEST_EVENTS, event_file};
pub(crate) use source::{class_of_path, read_plain};
pub use source_package::SourcePackage;
pub use ticket::Ticket;
pub use tree::{Moment, TreeReader, tree};
pub use unread::Unread;
pub use work::Work;
pub use work_counts::WorkCounts;

#[cfg(test)]
mod path_tests;
