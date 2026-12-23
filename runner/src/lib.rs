//! Library half of the `xtask` harness runner.

pub mod agent;
pub mod artifacts;
pub mod branch;
pub mod checks;
mod child;
pub mod clock;
pub mod commands;
pub mod commit_message;
pub mod config;
pub mod exit;
#[cfg(test)]
mod fixture;
pub mod git;
pub mod github;
pub mod hash;
pub mod ledger;
pub mod markdown;
pub mod output;
pub mod pack;
pub mod parsers;
pub mod policy;
pub mod real_path;
pub mod record;
pub mod repo;
pub mod retired;
pub mod runner_name;
pub mod scaffold;
pub mod sha256;
pub mod snapshot;
pub mod swap;
pub mod sync;
pub mod syntax;
pub mod trailers;
pub mod vcs;
pub mod verify;
pub mod walk;
pub mod workspace;
