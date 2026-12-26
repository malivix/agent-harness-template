//! Library half of the `xtask` harness runner.

#[cfg(not(any(target_os = "linux", target_os = "macos")))]
compile_error!("harness runs on Linux and macOS only");

pub mod agent;
pub mod artifacts;
pub mod branch;
pub mod checks;
mod child;
pub mod clock;
pub mod commands;
pub mod commit_message;
pub mod config;
mod environment;
pub mod exit;
#[cfg(test)]
mod fixture;
pub mod git;
pub mod github;
pub mod hash;
mod jj;
pub mod language;
pub mod ledger;
pub mod markdown;
pub mod output;
pub mod own_paths;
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
pub mod trailers;
pub mod user_settings;
pub mod vcs;
pub mod verify;
pub mod walk;
pub mod workspace;
