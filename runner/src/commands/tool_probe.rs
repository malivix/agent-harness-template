//! The same bounded version command for verification and setup.

use std::io::{self, IsTerminal};
use std::path::Path;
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
pub(super) fn installed(
    root: &Path,
    tool: &tools::Tool,
    gates: Option<&GatesFile>,
    tier: Option<Tier>,
) -> Result<Installed, HarnessError> {
    let seconds = gates.and_then(|file| {
        [Tier::Fast, Tier::Full, Tier::Scheduled]
            .into_iter()
            .filter(|candidate| tier.is_none_or(|selected| selected == *candidate))
            .flat_map(|candidate| candidate.steps(file))
            .filter(|step| step.tool.as_deref() == Some(&tool.key))
            .find_map(|step| step.timeout_s)
    });
    let path = tools::binary_path(root, &tool.key);
    probe_before(&path, tool, Some(setup_deadline(seconds)))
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
