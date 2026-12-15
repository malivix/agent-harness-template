//! Parses the command line by hand and runs the command it names.

pub mod accept;
pub mod bench;
mod blocked;
mod check_harness;
mod commit_msg;
pub mod doctor;
mod improve;
pub mod init;
mod lease;
pub mod ledger_cmd;
mod owner_queue;
mod pinned;
pub mod ratchet_update;
mod stats;
pub mod sync;
mod tool_probe;
pub mod tools_install;
mod trust_cmd;
pub mod upgrade;
mod upstream;
pub mod verify;
mod workon;
mod workspace_cmd;

pub(crate) use check_harness::problem_line;

use crate::exit::{ExitCode, HarnessError};

/// The usage line for an unknown or missing command.
const USAGE: &str = "usage: cargo xtask <verify|check-harness|check|doctor|tools|pinned|\
                     workon|commit-msg|blocked|ratchet|bench|\
                     accept|init|sync|upgrade|workspace|lease|ledger|improve|\
                     owner-queue|link-locations|stats|upstream|trust|version|help> ...";

const BUILD: &str = env!("HARNESS_BUILD_REVISION");

fn version() -> String {
    format!(
        "harness {} (build revision {BUILD})",
        env!("CARGO_PKG_VERSION")
    )
}

/// Compare the build HEAD with the commit used for the render. Never infer a pin from a tag.
pub(crate) fn revision_hint(pin: &str) -> Option<String> {
    if BUILD == pin {
        return None;
    }
    let status = if BUILD == "unknown" {
        "runner build revision unknown".to_owned()
    } else {
        format!("runner build revision {BUILD} differs from the pin")
    };
    Some(format!(
        "{status}. Install runner {pin} and check again before running harness sync"
    ))
}

/// What a command prints on stdout and how it ends.
#[derive(Debug)]
pub struct Report {
    /// Lines for stdout, in order.
    pub lines: Vec<String>,
    /// The exit code.
    pub code: ExitCode,
}

/// Runs the command named by the first argument.
///
/// # Errors
///
/// Returns a [`HarnessError`] for a bad command line, a bad config or a missing tool.
pub fn run(args: &[String]) -> Result<Report, HarnessError> {
    match args.split_first() {
        Some((name, [])) if matches!(name.as_str(), "help" | "--help" | "-h") => Ok(Report {
            lines: vec![USAGE.to_owned()],
            code: ExitCode::Success,
        }),
        Some((name, [])) if matches!(name.as_str(), "version" | "--version") => Ok(Report {
            lines: vec![version()],
            code: ExitCode::Success,
        }),
        Some((name, rest)) if name == "check-harness" => check_harness::run_harness(rest),
        Some((name, rest)) if name == "check" => check_harness::run_check(rest),
        Some((name, rest)) if name == "doctor" => doctor::run(rest),
        Some((name, rest)) if name == "tools" => tools_install::run(rest),
        Some((name, rest)) if name == "verify" => verify::run(rest),
        Some((name, rest)) if name == "link-locations" => verify::decode_links(rest),
        Some((name, rest)) if name == "pinned" => pinned::run(rest),
        Some((name, rest)) if name == "workon" => workon::run(rest),
        Some((name, rest)) if name == "commit-msg" => commit_msg::run(rest),
        Some((name, rest)) if name == "blocked" => blocked::run(rest),
        Some((name, rest)) if name == "ratchet" => ratchet_update::run(rest),
        Some((name, rest)) if name == "bench" => bench::run(rest),
        Some((name, rest)) if name == "accept" => accept::run(rest),
        // Stages S5 and S6: workspace, leases, ledger and the improvement loop.
        Some((name, rest)) if name == "workspace" => workspace_cmd::run(rest),
        Some((name, rest)) if name == "lease" => lease::run(rest),
        Some((name, rest)) if name == "ledger" => ledger_cmd::run(rest),
        Some((name, rest)) if name == "improve" => improve::run(rest),
        Some((name, rest)) if name == "owner-queue" => owner_queue::run(rest),
        Some((name, rest)) if name == "stats" => stats::run(rest),
        Some((name, rest)) if name == "upstream" => upstream::run(rest),
        Some((name, rest)) if name == "sync" => sync::run(rest),
        Some((name, rest)) if name == "init" => init::run(rest),
        Some((name, rest)) if name == "upgrade" => upgrade::run(rest),
        Some((name, rest)) if name == "trust" => trust_cmd::run(rest),
        Some((name, _)) => Err(HarnessError::Usage(format!(
            "unknown command `{name}`\n{USAGE}"
        ))),
        None => Err(HarnessError::Usage(USAGE.to_owned())),
    }
}
