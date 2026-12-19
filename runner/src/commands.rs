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

/// The usage line of command `name`, for `harness <name> --help`. A command with no usage
/// line of its own gets the general one; an unknown command is a usage error.
fn help(name: &str) -> Result<Report, HarnessError> {
    let usage = match name {
        "verify" => verify::USAGE,
        "doctor" => doctor::USAGE,
        "tools" => tools_install::USAGE,
        "pinned" => pinned::USAGE,
        "workon" => workon::USAGE,
        "commit-msg" => commit_msg::USAGE,
        "blocked" => blocked::USAGE,
        "ratchet" => ratchet_update::USAGE,
        "bench" => bench::USAGE,
        "accept" => accept::USAGE,
        "workspace" => workspace_cmd::USAGE,
        "lease" => lease::USAGE,
        "ledger" => ledger_cmd::USAGE,
        "improve" => improve::USAGE,
        "owner-queue" => owner_queue::USAGE,
        "stats" => stats::USAGE,
        "upstream" => upstream::USAGE,
        "sync" => sync::USAGE,
        "init" => init::USAGE,
        "upgrade" => upgrade::USAGE,
        "trust" => trust_cmd::USAGE,
        "check-harness" | "check" | "version" | "help" => USAGE,
        other => {
            return Err(HarnessError::Usage(format!(
                "unknown command `{other}`\n{USAGE}"
            )));
        }
    };
    Ok(Report {
        lines: vec![usage.to_owned()],
        code: ExitCode::Success,
    })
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
        // `link-locations` prints its own usage.
        Some((name, [flag]))
            if matches!(flag.as_str(), "--help" | "-h") && name != "link-locations" =>
        {
            help(name)
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    fn args(list: &[&str]) -> Vec<String> {
        list.iter().map(|arg| (*arg).to_owned()).collect()
    }

    #[test]
    fn each_command_prints_its_usage_for_help() {
        let verify = run(&args(&["verify", "--help"])).unwrap();
        assert_eq!(verify.code, ExitCode::Success);
        assert!(verify.lines[0].starts_with("usage: cargo xtask verify <fast|full|scheduled>"));
        assert_eq!(
            run(&args(&["doctor", "-h"])).unwrap().lines,
            [doctor::USAGE]
        );
        assert_eq!(run(&args(&["check", "--help"])).unwrap().lines, [USAGE]);
        run(&args(&["nope", "--help"])).unwrap_err();
    }
}
