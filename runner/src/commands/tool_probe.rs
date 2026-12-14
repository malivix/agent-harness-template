//! The same bounded version command for verification and setup.

use std::io::{self, IsTerminal};
use std::path::Path;
use std::process::Command;
use std::time::{Duration, Instant};

use crate::config::gates::{FAST_DEADLINE_S, GatesFile};
use crate::config::tools::{self, Installed};
use crate::exit::HarnessError;
use crate::verify::plan::{Place, Tier};
use crate::verify::run_step::{Deadline, Listing, capture_output};

/// Setup has no tier clock. Use the existing fast limit for unassigned tools
/// and diagnostics. Preserve terminal signals in interactive sessions. For
/// unattended setup, use the same group cleanup as CI verification.
pub(super) fn setup_deadline(seconds: Option<u32>) -> Deadline {
    let terminal = io::stdin().is_terminal();
    Deadline {
        start: Instant::now(),
        limit: Duration::from_secs(u64::from(seconds.unwrap_or(FAST_DEADLINE_S))),
        place: if terminal { Place::Local } else { Place::Ci },
    }
}

/// Use the first step that names the key in the selected tier or in tier order.
pub(super) fn tool_deadline(
    tool: &tools::Tool,
    gates: Option<&GatesFile>,
    tier: Option<Tier>,
) -> Deadline {
    let seconds = gates.and_then(|file| {
        [Tier::Fast, Tier::Full, Tier::Scheduled]
            .into_iter()
            .filter(|candidate| tier.is_none_or(|selected| selected == *candidate))
            .flat_map(|candidate| candidate.steps(file))
            .filter(|step| step.tool.as_deref() == Some(&tool.key))
            .find_map(|step| step.timeout_s)
    });
    setup_deadline(seconds)
}

/// Hash the file under the same deadline as the version command.
pub(super) fn digest_before(
    path: &Path,
    deadline: Option<Deadline>,
) -> Result<String, HarnessError> {
    let (program, args) = crate::hash::hash_command(path);
    let mut command = Command::new(program);
    command.args(args).env_remove("GH_TOKEN");
    let failed = |cause: String| HarnessError::Environment {
        what: format!("cannot hash `{}` with `{program}`: {cause}", path.display()),
        install: format!("check `{program}`, file access and the time limit"),
    };
    match capture_output(&mut command, deadline) {
        Err(error) | Ok(Listing::StartError(error)) => Err(failed(error.to_string())),
        Ok(Listing::Output(output)) if output.status == Some(0) => {
            crate::hash::digest_in(&String::from_utf8_lossy(&output.stdout))
                .ok_or_else(|| failed("missing SHA-256".to_owned()))
        }
        Ok(Listing::Output(output)) => Err(failed(output.status.map_or_else(
            || "process stopped without a status".to_owned(),
            |status| format!("exit status `{status}`"),
        ))),
    }
}

pub(super) fn installed(
    root: &Path,
    tool: &tools::Tool,
    gates: Option<&GatesFile>,
    tier: Option<Tier>,
) -> Result<Installed, HarnessError> {
    let deadline = Some(tool_deadline(tool, gates, tier));
    let path = tools::binary_path(root, &tool.key);
    pinned_before(&path, tool, deadline, || {
        "cargo xtask tools install".to_owned()
    })
}

pub(super) fn pinned_before(
    path: &Path,
    tool: &tools::Tool,
    deadline: Option<Deadline>,
    recovery: impl Fn() -> String,
) -> Result<Installed, HarnessError> {
    let found = tool.checked_probe(
        path,
        |file| digest_before(file, deadline),
        || probe_before(path, tool, deadline),
        recovery,
    )?;
    if let Some(limit) = deadline {
        limit.check()?;
    }
    Ok(found)
}

/// Check the deadline again after parsing, even for an absent tool.
pub(super) fn probe_before(
    path: &Path,
    tool: &tools::Tool,
    deadline: Option<Deadline>,
) -> Result<Installed, HarnessError> {
    let result = tools::probe_with(path, tool, |command| {
        match capture_output(command, deadline)? {
            Listing::StartError(error) => Err(error),
            Listing::Output(output) => tools::reported_version(
                output.status,
                &output.stdout,
                &output.stderr,
                deadline.map(|d| d.start + d.limit),
            ),
        }
    })?;
    if let Some(limit) = deadline {
        limit.check()?;
    }
    Ok(result)
}
